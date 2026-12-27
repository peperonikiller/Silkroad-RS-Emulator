// Global questcontentsdata assigns a different quest ID to each town.
// One per-character completion lock spans all towns and all level brackets.
pub(super) const LAMP_IDS: &[u32] = &[
    1685, 1686, 1687, 1688, 1689, 1690, 1691, 1692, 1693, 1694, 1695, 1696, 1697, 1698, 1699, 1700, 1701, 1702, 1703,
    1704, 1705, 1706, 1707, 1708, 1709, 1770, 1771, 1772, 1773, 1774, 1775, 1776, 1777, 1778, 1779,
];
const MANAGERS: &[u32] = &[40775, 40771, 40772, 40773, 40774, 40776, 40777, 40778];
pub(super) fn lamp_range(id: u32) -> Option<std::ops::RangeInclusive<u8>> {
    Some(match id {
        1685..=1689 => 71..=80,
        1690..=1694 => 81..=90,
        1695..=1699 => 91..=100,
        1700..=1704 => 101..=110,
        1705..=1709 => 111..=120,
        1770..=1774 => 121..=125,
        1775..=1779 => 126..=140,
        _ => return None,
    })
}
macro_rules! lamp {
    ($id:literal, $name:literal, $giver:literal, $marker:literal) => {
        More {
            rule: HuntDefinition {
                id: $id,
                code: $name,
                giver: $giver,
                turn_in: 40775,
                turn_in_line: 5,
                ready_line: 5,
                monsters: &[($marker, 1)],
                collection: Some(CollectionDefinition {
                    items: &[41436],
                    sources: &[($marker, 1)],
                }),
                item_reward: Some((41440, 1)),
                ..PLAIN.rule
            },
            talk: "QSP_DAILY_LAMP",
            lines: Lines {
                offer: 1,
                again: 1,
                accepted: 2,
                refused: 3,
                progress: 4,
                full: 4,
            },
            limit: QuestLimit::Daily,
            same_day: LAMP_IDS,
            givers: &[$giver],
            receivers: MANAGERS,
            ..PLAIN
        }
    };
}
pub(super) const LAMPS: &[More] = &[
    lamp!(1685, "QSP_DAILY_LAMP_01", 40775, 3865),
    lamp!(1686, "QSP_DAILY_LAMP_01_CH", 40771, 3865),
    lamp!(1687, "QSP_DAILY_LAMP_01_WC", 40772, 3865),
    lamp!(1688, "QSP_DAILY_LAMP_01_EU", 40773, 3865),
    lamp!(1689, "QSP_DAILY_LAMP_01_CA", 40774, 3865),
    lamp!(1690, "QSP_DAILY_LAMP_02", 40775, 14795),
    lamp!(1691, "QSP_DAILY_LAMP_02_CH", 40771, 14795),
    lamp!(1692, "QSP_DAILY_LAMP_02_WC", 40772, 14795),
    lamp!(1693, "QSP_DAILY_LAMP_02_EU", 40773, 14795),
    lamp!(1694, "QSP_DAILY_LAMP_02_CA", 40774, 14795),
    lamp!(1695, "QSP_DAILY_LAMP_03", 40775, 14810),
    lamp!(1696, "QSP_DAILY_LAMP_03_CH", 40771, 14810),
    lamp!(1697, "QSP_DAILY_LAMP_03_WC", 40772, 14810),
    lamp!(1698, "QSP_DAILY_LAMP_03_EU", 40773, 14810),
    lamp!(1699, "QSP_DAILY_LAMP_03_CA", 40774, 14810),
    lamp!(1700, "QSP_DAILY_LAMP_04", 40775, 26726),
    lamp!(1701, "QSP_DAILY_LAMP_04_CH", 40771, 26726),
    lamp!(1702, "QSP_DAILY_LAMP_04_WC", 40772, 26726),
    lamp!(1703, "QSP_DAILY_LAMP_04_EU", 40773, 26726),
    lamp!(1704, "QSP_DAILY_LAMP_04_CA", 40774, 26726),
    lamp!(1705, "QSP_DAILY_LAMP_05", 40775, 38537),
    lamp!(1706, "QSP_DAILY_LAMP_05_CH", 40771, 38537),
    lamp!(1707, "QSP_DAILY_LAMP_05_WC", 40772, 38537),
    lamp!(1708, "QSP_DAILY_LAMP_05_EU", 40773, 38537),
    lamp!(1709, "QSP_DAILY_LAMP_05_CA", 40774, 38537),
    lamp!(1770, "QSP_DAILY_LAMP_06", 40775, 40380),
    lamp!(1771, "QSP_DAILY_LAMP_06_CH", 40771, 40380),
    lamp!(1772, "QSP_DAILY_LAMP_06_WC", 40772, 40380),
    lamp!(1773, "QSP_DAILY_LAMP_06_EU", 40773, 40380),
    lamp!(1774, "QSP_DAILY_LAMP_06_CA", 40774, 40380),
    lamp!(1775, "QSP_DAILY_LAMP_07", 40775, 41026),
    lamp!(1776, "QSP_DAILY_LAMP_07_CH", 40771, 41026),
    lamp!(1777, "QSP_DAILY_LAMP_07_WC", 40772, 41026),
    lamp!(1778, "QSP_DAILY_LAMP_07_EU", 40773, 41026),
    lamp!(1779, "QSP_DAILY_LAMP_07_CA", 40774, 41026),
];
