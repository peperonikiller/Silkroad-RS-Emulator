use pk2_sync::sync::readonly::Pk2;
use silkroad_data::itemdata::load_item_map;

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2 from iSRO 1.696"]
fn rolled_sword_and_recovered_dagger_match_shop_quotes() {
    let path = std::env::var_os("SILKROAD_MEDIA_PK2").expect("set SILKROAD_MEDIA_PK2");
    let media = Pk2::open_readonly(path, "169841").expect("open Media.pk2");
    let items = load_item_map(&media).expect("load item references");

    // The equipped sword and the +4 dagger recovered from the middle buyback entry.
    // Both current values exceed the unrolled maximum, but both need repairs.
    let mut total = 0;
    for (id, variance, current, maximum, quote) in [(10775, 95, 63, 70, 19), (10739, 528, 77, 83, 15)] {
        let item = items.find_id(id).expect("missing repair fixture");
        assert!(current > item.max_durability(0));
        assert_eq!(item.max_durability(variance), maximum, "item {id}");
        let price = item.repair_price(current, variance);
        assert_eq!(price, quote, "item {id}");
        assert_eq!(item.repair_price(maximum, variance), 0, "item {id}");
        total += price;
    }
    assert_eq!(total, 34);
}
