use super::{Admin, Failure, Search};
use crate::world::{WorldData, BLOWFISH_KEY};
use axum::{extract::State, Json};
use base64::{engine::general_purpose::STANDARD, Engine};
use pk2_sync::sync::readonly::Pk2;
use serde::Serialize;
use silkroad_data::itemdata::RefItemData;
use silkroad_definitions::type_id::{ObjectConsumable, ObjectItem, ObjectType};
use std::{
    collections::HashMap,
    io::{Read, Seek},
    path::Path,
};

pub(super) fn stack(item: &RefItemData) -> Option<i16> {
    let obj = ObjectType::from_type_id(&item.common.type_id)?;
    // Trade goods live in a transport. A character could never get rid of them.
    if crate::game::companions::is_trade_goods(item) {
        return None;
    }
    if !item.common.service || !item.common.id.starts_with("ITEM_") || item.common.id.contains("_DUMMY") {
        return None;
    }
    match obj {
        ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Currency(_))) => None,
        ObjectType::Item(
            ObjectItem::Equippable(_) | ObjectItem::Pet(_) | ObjectItem::Trade(_) | ObjectItem::Summon(_),
        ) => Some(1),
        ObjectType::Item(_) => Some(item.max_stack_size.clamp(1, i16::MAX as u16) as i16),
        _ => None,
    }
}

fn text(media: &pk2_sync::sync::Pk2<impl Read + Seek>, name: &str) -> Option<String> {
    let mut bytes = Vec::new();
    media
        .open_file(format!("/server_dep/silkroad/textdata/{name}"))
        .ok()?
        .read_to_end(&mut bytes)
        .ok()?;
    if let Some(data) = bytes.strip_prefix(&[255, 254]) {
        Some(String::from_utf16_lossy(
            &data
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        ))
    } else {
        Some(
            String::from_utf8_lossy(&bytes)
                .trim_start_matches('\u{feff}')
                .to_owned(),
        )
    }
}

fn rows(media: &pk2_sync::sync::Pk2<impl Read + Seek>, list: &str, mut row: impl FnMut(&[&str])) {
    for file in text(media, list)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|f| f.to_ascii_lowercase().ends_with(".txt"))
    {
        if let Some(data) = text(media, file) {
            for line in data.lines().filter(|s| s.starts_with("1\t")) {
                row(&line.split('\t').take(55).collect::<Vec<_>>());
            }
        }
    }
}

struct Entry {
    id: i32,
    code: String,
    name: String,
    icon: String,
    stack: i16,
    level: i16,
}

static LABELS:std::sync::OnceLock<HashMap<String,String>>=std::sync::OnceLock::new();
pub(crate) fn quest_label(key: &str) -> Option<&str> {
    LABELS.get()?.get(key).map(String::as_str)
}

pub(crate) fn load_labels(media:&pk2_sync::sync::Pk2<impl Read+Seek>, quests: &silkroad_data::quest::QuestCatalog){
    LABELS.get_or_init(||{
        let mut names=HashMap::new();
        for file in ["textdata_equip&skill.txt","textdata_object.txt"]{
            rows(media,file,|f|{
                if let (Some(k),Some(v))=(f.get(2),[9,13,14].iter().filter_map(|i|f.get(*i)).find(|v|!v.is_empty()&&**v!="0")){
                    if k.starts_with("SN_SKILL_")||k.starts_with("SN_MOB_")||k.starts_with("SN_NPC_"){
                        names.insert(k.to_string(),v.to_string());
                    }
                }
            });
        }
        let keys: std::collections::HashSet<_> = quests.iter()
            .flat_map(|q| std::iter::once(&q.name_key).chain(&q.objective_keys))
            .map(String::as_str).collect();
        for file in ["textquest_speech&name.txt", "textquest_otherstring.txt", "textquest_queststring.txt"] {
            rows(media, file, |f| {
                if let (Some(&key), Some(&value)) = (f.get(2), f.get(9)) {
                    if keys.contains(key) && !value.is_empty() && value != "0" {
                        names.insert(key.to_owned(), value.chars().take(160).collect());
                    }
                }
            });
        }
        names
    });
}
pub(crate) fn label(id:&str)->&str {
    let Some(names)=LABELS.get() else{return id};
    let key=format!("SN_{id}");
    names.get(&key).or_else(||key.rsplit_once('_').and_then(|(name,_)|names.get(name))).map(String::as_str).unwrap_or(id)
}

fn catalogue(path: &Path) -> Result<Vec<Entry>, Failure> {
    let media = Pk2::open_readonly(path, BLOWFISH_KEY).map_err(|_| Failure::Unavailable)?;
    let mut names = HashMap::new();
    for file in ["textdata_object.txt", "textdata_equip&skill.txt", "textuisystem.txt"] {
        rows(&media, file, |f| {
            if let (Some(key), Some(value)) = (
                f.get(2),
                [9, 13, 14]
                    .iter()
                    .filter_map(|i| f.get(*i))
                    .find(|v| !v.is_empty() && **v != "0"),
            ) {
                names.insert(key.to_string(), value.to_string());
            }
        });
    }
    let mut entries = HashMap::new();
    rows(&media, "itemdata.txt", |f| {
        let Some(id) = f.get(1).and_then(|s| s.parse::<u32>().ok()) else {
            return;
        };
        let Some(item) = WorldData::items().find_id(id) else {
            return;
        };
        let Some(stack) = stack(item) else { return };
        let Some(icon) = f
            .get(54)
            .filter(|p| p.to_ascii_lowercase().ends_with(".ddj") && !p.contains(".."))
        else {
            return;
        };
        if f[2] != item.common.id {
            return;
        }
        let name = names.get(f[5]).unwrap_or(&item.common.id).clone();
        entries.insert(
            id,
            Entry {
                id: id as i32,
                code: item.common.id.clone(),
                name,
                icon: icon.replace('\\', "/"),
                stack,
                level: item.required_level.map_or(0, |n| n.get() as i16),
            },
        );
    });
    if entries.is_empty() {
        return Err(Failure::Unavailable);
    }
    Ok(entries.into_values().collect())
}

impl Admin {
    pub(super) async fn index(&self) -> Result<(), Failure> {
        self.indexed
            .get_or_try_init(|| async {
                let path = self.media.clone();
                let entries = tokio::task::spawn_blocking(move || catalogue(&path))
                    .await
                    .map_err(|_| Failure::Unavailable)??;
                let mut tx = self.pool.begin().await?;
                sqlx::query("DELETE FROM smc_item_lookup WHERE server_id=$1")
                    .bind(self.server)
                    .execute(&mut *tx)
                    .await?;
                for batch in entries.chunks(1000) {
                    sqlx::QueryBuilder::<sqlx::Postgres>::new(
                        "INSERT INTO smc_item_lookup(server_id,item_id,code,name,icon,stack_limit,required_level) ",
                    )
                    .push_values(batch, |mut b, r| {
                        b.push_bind(self.server)
                            .push_bind(r.id)
                            .push_bind(&r.code)
                            .push_bind(&r.name)
                            .push_bind(&r.icon)
                            .push_bind(r.stack)
                            .push_bind(r.level);
                    })
                    .build()
                    .execute(&mut *tx)
                    .await?;
                }
                tx.commit().await?;
                Ok::<(), Failure>(())
            })
            .await?;
        Ok(())
    }
}

// Decode only the top mip of a small item icon from the local archive.
pub(crate) fn icon(media: &pk2_sync::sync::Pk2<impl Read + Seek>, path: &str) -> Option<String> {
    image(media, &format!("/icon/{path}"))
}

fn image(media: &pk2_sync::sync::Pk2<impl Read + Seek>, path: &str) -> Option<String> {
    let mut bytes = Vec::new();
    media
        .open_file(path)
        .ok()?
        .take(1024 * 1024)
        .read_to_end(&mut bytes)
        .ok()?;
    if !bytes.starts_with(b"JMXVDDJ 1000") {
        return None;
    }
    let len = u32::from_le_bytes(bytes.get(12..16)?.try_into().ok()?) as usize;
    let mut decoder = dds::Decoder::new(bytes.get(20..12 + len)?).ok()?;
    let dims = decoder.main_size();
    let limit=if path.starts_with("/minimap/"){512}else{128};
    if !decoder.layout().is_texture() || dims.width > limit || dims.height > limit {
        return None;
    }
    let mut data = vec![0; dims.pixels() as usize * 4];
    decoder
        .read_surface(dds::ImageViewMut::new(&mut data, dims, dds::ColorFormat::RGBA_U8)?)
        .ok()?;
    let mut png = Vec::new();
    let mut enc = png::Encoder::new(&mut png, dims.width, dims.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().ok()?.write_image_data(&data).ok()?;
    Some(STANDARD.encode(png))
}

#[derive(Serialize, sqlx::FromRow)]
pub(super) struct ResultItem {
    id: i32,
    name: String,
    code: String,
    level: i16,
    stack: i16,
    #[serde(skip)]
    path: String,
    #[sqlx(skip)]
    icon: Option<String>,
}

pub(super) async fn items(
    State(admin): State<Admin>,
    Json(search): Json<Search>,
) -> Result<Json<Vec<ResultItem>>, Failure> {
    let q = search.query()?;
    let family = match search.family.as_deref().unwrap_or("") {
        "" => "", "mall" => "ITEM_MALL_", "event" => "ITEM_EVENT_",
        "ch" => "ITEM_CH_", "eu" => "ITEM_EU_", "etc" => "ITEM_ETC_",
        _ => return Err(Failure::Bad("Unknown catalogue category.")),
    };
    let words: Vec<_> = q.split_whitespace().filter(|w| *w != "*").map(str::to_lowercase).collect();
    let (low, high) = (search.min_level.unwrap_or(0), search.max_level.unwrap_or(i16::MAX));
    if low < 0 || high < low || words.len() > 12 {
        return Err(Failure::Bad("Check the level range or use fewer words."));
    }
    admin.index().await?;
    let mut result=sqlx::query_as::<_,ResultItem>("SELECT item_id AS id,name,code,required_level AS level,stack_limit AS stack,icon AS path
        FROM smc_item_lookup WHERE server_id=$1 AND required_level BETWEEN $4 AND $5
        AND starts_with(code,$6) AND (item_id::text=$2 OR NOT EXISTS (
            SELECT FROM unnest($7::text[]) AS token
            WHERE strpos(lower(name || ' ' || code),token)=0))
        ORDER BY (item_id::text=$2) DESC,(lower(code)=lower($2)) DESC,(lower(name)=lower($2)) DESC,
        starts_with(lower(name),lower($2)) DESC, name,required_level,item_id LIMIT 18 OFFSET $3")
        .bind(admin.server).bind(q.trim_start_matches('#')).bind(search.offset)
        .bind(low).bind(high).bind(family).bind(words).fetch_all(&admin.pool).await?;
    tokio::task::spawn_blocking(move || {
        if let Ok(media) = Pk2::open_readonly(&*admin.media, BLOWFISH_KEY) {
            for r in &mut result {
                r.icon = icon(&media, &r.path);
            }
        }
        Json(result)
    })
    .await
    .map_err(|_| Failure::Unavailable)
}

#[derive(serde::Deserialize)]
pub(super) struct Tile { pub(super) region:u16 }
pub(super) async fn map_tile(State(admin):State<Admin>,Json(t):Json<Tile>)->Result<Json<serde_json::Value>,Failure>{
    tokio::task::spawn_blocking(move||{
        let media=Pk2::open_readonly(&*admin.media,BLOWFISH_KEY).map_err(|_|Failure::Unavailable)?;
        let png=image(&media,&format!("/minimap/{}x{}.ddj",t.region&255,t.region>>8));
        Ok(Json(serde_json::json!({"png":png})))
    }).await.map_err(|_|Failure::Unavailable)?
}
// The model's index among enabled models of the same race and sex selects the face.
pub(super) async fn portraits(State(admin): State<Admin>) -> Result<Json<serde_json::Value>, Failure> {
    tokio::task::spawn_blocking(move || {
        let media = Pk2::open_readonly(&*admin.media, BLOWFISH_KEY).map_err(|_| Failure::Unavailable)?;
        let mut result = HashMap::new();
        for group in ["CHAR_CH_MAN", "CHAR_CH_WOMAN", "CHAR_EU_MAN", "CHAR_EU_WOMAN"] {
            let prefix = format!("{group}_");
            let mut ids: Vec<_> = WorldData::characters().iter()
                .filter(|c| c.common.service && c.common.id.starts_with(&prefix))
                .map(|c| c.common.ref_id).collect();
            ids.sort_unstable();
            for (i, id) in ids.into_iter().enumerate() {
                let path = format!("/interface/character/{}{}.ddj", group.to_lowercase(), i + 1);
                if let Some(png) = image(&media, &path) {
                    result.insert(id, png);
                }
            }
        }
        let mut palette = Vec::new();
        media.open_file("/silk.dat").map_err(|_| Failure::Unavailable)?
            .take(769).read_to_end(&mut palette).map_err(|_| Failure::Unavailable)?;
        if palette.len()!=768 { return Err(Failure::Unavailable); }
        Ok(Json(serde_json::json!({"faces":result,"palette":palette})))
    }).await.map_err(|_| Failure::Unavailable)?
}
