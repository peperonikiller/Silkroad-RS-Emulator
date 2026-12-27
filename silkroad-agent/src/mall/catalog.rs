use crate::{ext::DbPool, game::attendance::rewards::rows, server_plugin::ServerId, tasks::TaskCreator};
use bevy::prelude::*;
use pk2_sync::sync::Pk2;
use serde::Serialize;
use silkroad_data::{datamap::DataMap, itemdata::RefItemData, FileError};
use std::{
    collections::BTreeMap,
    io::{Read, Seek},
    sync::OnceLock,
};

#[derive(Serialize)]
struct Offer {
    package_id: i32,
    tab: String,
    title: String,
    code: String,
    ref_id: i32,
    amount: i32,
    premium: bool,
    price: i32,
    tooltip: String,
    icon_png: String,
}
struct Catalog {
    offers: Vec<Offer>,
    item_names: BTreeMap<String, String>,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

pub(crate) fn item_name(code: &str) -> Option<&'static str> {
    CATALOG.get()?.item_names.get(code).map(String::as_str)
}

// Tooltip fields may contain literal newlines inside the client markup.
// Split on records, never on individual lines of a description.
fn clean(value: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for ch in value.chars() {
        match ch {
            '<' => {
                tag = true;
                out.push(' ');
            },
            '>' => tag = false,
            _ if !tag => out.push(ch),
            _ => {},
        }
    }
    out.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(3000)
        .collect()
}

fn read(media: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) -> Result<Catalog, FileError> {
    let mut tabs = BTreeMap::new();
    rows(media, "refshoptab.txt", |r| {
        if let Some(&tab) = r.get(3) {
            if tab.starts_with("MALL_") || tab.starts_with("PRE_MALL_") {
                tabs.insert(tab.to_owned(), tab.starts_with("PRE_"));
            }
        }
    })?;
    let mut goods = BTreeMap::new();
    rows(media, "refshopgoods.txt", |r| {
        if let [_, _, tab, key, ..] = r {
            if let Some(&premium) = tabs.get(*tab) {
                goods.insert(key.to_string(), (tab.to_string(), premium));
            }
        }
    })?;
    let mut prices = BTreeMap::new();
    rows(media, "refpricepolicyofitem.txt", |r| {
        if let [_, _, key, currency, _, cost, ..] = r {
            if let Some((_, premium)) = goods.get(*key) {
                if *currency == if *premium { "2048" } else { "2" } {
                    let price = cost.parse::<i32>().ok().filter(|n| *n > 0);
                    prices.entry(key.to_string()).and_modify(|v| *v = None).or_insert(price);
                }
            }
        }
    })?;
    let mut contents = BTreeMap::new();
    rows(media, "refscrapofpackageitem.txt", |r| {
        if let [_, _, key, code, "0", "0", units, ..] = r {
            let item = items.find_code(code).filter(|x| x.common.service);
            let single = item
                .zip(units.parse::<u16>().ok())
                .map(|(x, n)| (x.common.ref_id, code.to_string(), n.max(1)));
            contents
                .entry(key.to_string())
                .and_modify(|v| *v = None)
                .or_insert(single);
        } else if let Some(&key) = r.get(2) {
            contents.insert(key.to_string(), None);
        }
    })?;
    let mut names = BTreeMap::new();
    for table in ["textdata_object.txt", "textdata_equip&skill.txt", "textuisystem.txt"] {
        use crate::game::attendance::rewards::text;
        let list = text(media, table)?;
        for part in list.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let file = text(media, part)?;
            let mut record = String::new();
            for line in file.lines().chain(["0\t"]) {
                if line.starts_with("1\t") || line.starts_with("0\t") {
                    if record.starts_with("1\t") {
                        let cols = record.split('\t').collect::<Vec<_>>();
                        if let Some(key) = cols.get(2) {
                            if let Some(label) = [9, 13, 14]
                                .iter()
                                .filter_map(|&i| cols.get(i).copied())
                                .find(|s| !s.is_empty() && *s != "0")
                            {
                                names.insert(key.to_string(), clean(label));
                            }
                        }
                    }
                    record.clear();
                } else {
                    record.push(' ');
                }
                record.push_str(line);
            }
        }
    }
    let mut presentation = BTreeMap::new();
    // There are active lamp items but no published packages in Global 1.697.
    // Reserve local package IDs outside the native range for the Rusty prices.
    let lamps = [(1_900_041_385, "ITEM_MALL_ALL_LAMP", false), (1_900_041_401, "ITEM_PRE_MALL_ALL_LAMP", true)];
    let wanted = contents
        .values()
        .flatten()
        .map(|(_, code, _)| code.as_str())
        .chain(lamps.iter().map(|row| row.1))
        .collect::<std::collections::HashSet<_>>();
    // Take Log also contains retired offers, event items and deliveries outside the shop.
    let mut item_names = BTreeMap::new();
    rows(media, "itemdata.txt", |r| {
        if let [_, _, code, _, _, key, ..] = r {
            if let Some(name) = names.get(*key).filter(|s| !s.is_empty() && *s != code) {
                item_names.insert(code.to_string(), name.clone());
            }
        }
        if r.len() > 54 && wanted.contains(r[2]) {
            let desc = names
                .get(r[6])
                .or_else(|| names.get(&format!("{}_TUR", r[6])))
                .cloned()
                .unwrap_or_default();
            let icon = crate::management::admin::catalogue::icon(media, &r[54].replace('\\', "/")).unwrap_or_default();
            presentation.insert(r[2].to_owned(), (desc, icon));
        }
    })?;
    let mut result = vec![];
    rows(media, "refpackageitem.txt", |r| {
        let [_, _, id, key, _, _, name, ..] = r else { return };
        let Some((tab, premium)) = goods.get(*key) else { return };
        let Some(Some(&price)) = prices.get(*key).map(Option::as_ref) else {
            return;
        };
        let Some(Some((reference, code, n))) = contents.get(*key) else {
            return;
        };
        let Ok(package_id) = id.parse::<i32>() else { return };
        let title = names
            .get(*name)
            .filter(|s| !s.is_empty() && *s != code)
            .or_else(|| item_names.get(code))
            .cloned()
            .unwrap_or_else(|| code.trim_start_matches("ITEM_").replace('_', " "));
        let (tooltip, icon_png) = presentation.get(code).cloned().unwrap_or_default();
        result.push(Offer {
            tooltip,
            icon_png,
            package_id,
            tab: tab.clone(),
            title,
            code: code.clone(),
            ref_id: *reference as i32,
            amount: i32::from(*n),
            premium: *premium,
            price,
        });
    })?;
    // The chest stores an item code, not a package ID. Prefer the shop label
    // only when every package for that item agrees.
    for (package_id,code,premium) in lamps {
        let Some(item)=items.find_code(code).filter(|i|i.common.service) else {continue};
        if result.iter().any(|o|o.code==code || o.package_id==package_id){continue}
        let (_,icon_png)=presentation.get(code).cloned().unwrap_or_default();
        result.push(Offer {package_id, tab: if premium {"PRE_MALL_CONSUME_SPECIAL"}else{"MALL_CONSUME_SPECIAL"}.into(),
            title:"Genie's Lamp".into(), code:code.into(), ref_id:item.common.ref_id as i32,amount:1,premium,price:10,
            tooltip:"Level 71 and above. Exchange one lamp with the Homeless Genie for one random reward. No daily quest required.".into(),icon_png});
    }
    let mut titles = BTreeMap::new();
    for offer in &result {
        titles.entry(&offer.code)
            .and_modify(|title| {
                if *title != Some(&offer.title) {
                    *title = None;
                }
            })
            .or_insert(Some(&offer.title));
    }
    for (code, title) in titles {
        if let Some(title) = title {
            item_names.insert(code.clone(), title.clone());
        }
    }
    Ok(Catalog { offers: result, item_names })
}
pub(crate) fn load(media: &Pk2<impl Read + Seek>, items: &DataMap<RefItemData>) {
    match read(media, items) {
        Ok(catalog) => {
            info!(count = catalog.offers.len(), "Read Silk shop listings");
            let _ = CATALOG.set(catalog);
        },
        Err(err) => warn!(%err,"Unable to load Silk shop listings"),
    }
}

async fn sync(db: &sqlx::PgPool, server: i32, offers: &[Offer]) -> Result<(), sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM silk_catalog WHERE server_id=$1")
        .bind(server)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO silk_catalog(server_id,package_id,tab,title,code,ref_id,amount,premium,price,tooltip,icon_png) SELECT $1,p.* FROM jsonb_to_recordset($2::jsonb) AS p(package_id integer,tab text,title text,code text,ref_id integer,amount integer,premium boolean,price integer,tooltip text,icon_png text)")
 .bind(server).bind(serde_json::to_string(offers).expect("plain scalar fields")).execute(&mut *tx).await?;
    tx.commit().await
}
pub(super) fn publish(db: Res<DbPool>, server: Res<ServerId>, tasks: Res<TaskCreator>) {
    let pool = sqlx::PgPool::clone(&db);
    let id = i32::from(server.0);
    tasks.spawn(async move {
        if let Err(e) = sync(&pool, id, CATALOG.get().map_or(&[], |c| c.offers.as_slice())).await {
            warn!(%e,"Silk catalog sync failed");
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "1.696 Media and disposable test DB"]
    fn local_catalog() {
        let pk = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
            crate::world::BLOWFISH_KEY,
        )
        .unwrap();
        let items = crate::world::packed_test_items();
        let catalog = read(&pk, items).unwrap();
        let table = catalog.offers;
        for offer in &table {
            assert_eq!(catalog.item_names.get(&offer.code), Some(&offer.title));
            assert!(!offer.title.is_empty() && !offer.title.starts_with("ITEM_"));
        }
        assert_eq!(catalog.item_names["ITEM_PRE_MALL_REVERSE_RETURN_SCROLL"], "Reverse Return Scroll");
        assert_eq!(catalog.item_names["ITEM_PRE_MALL_AVATAR_M_EVENT_WINTER"], "White Knight Dress (M)");
        assert_eq!(catalog.item_names["ITEM_PET2_GOODS_SATIETY"], "Fellow Feed Sack (Lv. 1)");
        println!(
            "rows {} premium {}",
            table.len(),
            table.iter().filter(|v| v.premium).count()
        );
        println!(
            "icons {} descriptions {}",
            table.iter().filter(|o| !o.icon_png.is_empty()).count(),
            table.iter().filter(|o| !o.tooltip.is_empty()).count()
        );
        assert_eq!(table.len(), 839);
        let distinct: BTreeMap<_, _> = table.iter().map(|o| (o.ref_id, o)).collect();
        assert_eq!(distinct.len(), 427);
        for (id, offer) in distinct {
            let reference = items.find_code(&offer.code).unwrap();
            assert!(reference.common.service, "inactive item {}", offer.code);
            assert_eq!(id as u32, reference.common.ref_id);
            if std::env::var_os("SILKROAD_MALL_AUDIT").is_some() {
                println!("ITEM|{}|{}|{:?}|{:?}|{:?}", id, offer.code, reference.max_stack_size,
                    reference.linked_skill, reference.common.type_id.to_packed_le_bytes());
            }
        }
        assert!(table
            .iter()
            .all(|o| !o.tooltip.is_empty() && o.icon_png.starts_with("iVBOR")));
        assert_eq!(table.iter().filter(|v| v.premium).count(), 416);
        assert!(table.iter().all(|v| v.price > 0
            && v.amount > 0
            && v.amount <= i32::from(items.find_code(&v.code).unwrap().max_stack_size.max(1))));
        if let Ok(url) = std::env::var("SILKROAD_MALL_TEST_DATABASE") {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                let pool = sqlx::PgPool::connect(&url).await.unwrap();
                let server: i32 = sqlx::query_scalar("SELECT min(id)::integer FROM servers")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
                sync(&pool, server, &table).await.unwrap();
            });
        }
    }
}
