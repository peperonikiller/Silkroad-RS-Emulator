//! Numbers that the 1.696 client neither prints nor stores. They are local
//! balance decisions. `docs/skill-parity.md` lists the reason for each one.

/// Decay and Weaken lower a defence by the points in the skill data. Those
/// points can exceed the defence of a low level target, so they stop here.
pub const CURSE_MAX_DEFENSE_SHARE: f32 = 0.3;

// Impotent and Division change the finished damage by their percentage. Taken
// from the attack or the defence instead, 35 percent would cost a level 101
// monster more than 80 percent of its damage, because defence is subtracted.

/// Speed that Frostbite or Dull leaves. The client text only says that
/// "movement speed and attack speed will decrease", without a number.
pub const SLOWED_SPEED_SHARE: f32 = 0.65;

/// Parry rate that a shock takes, in percent. All ranks in the data hold 50 as
/// the third number of `es`. The client text says only that it is reduced.
pub const SHOCK_PARRY_LOSS_PCT: f32 = 50.0;

/// Short sight never shortens a reach below this, so a blade loses nothing. The
/// client text is about "long distance attacks". Unit of the weapon range.
pub const SHORT_SIGHT_LEAVES: f32 = 60.0;

/// The passives of European weapons and magic raise the attack by a percentage
/// that equals their level. European skills never ask for the mastery value
/// (MAAT), so in the original this probably stands in place of the mastery. Here
/// everybody has the mastery percentage already. Half of the passive goes on top.
pub const PASSIVE_ATTACK_SHARE: f32 = 0.5;

/// How often the reach of a song or dance is measured. The client only knows
/// the radius. A shorter time would make the icon of a member on the edge flicker.
pub const PARTY_AURA_CHECK_MS: u32 = 1_000;

/// Health that a hit costs an ice or fire wall. The client prints the last
/// number of `pw` as absorption, but it goes up to 123, so it cannot be a plain
/// percentage. Here 100 points halve the loss.
pub fn wall_loss(hit: u32, absorption: u32) -> u32 {
    (u64::from(hit) * 100).div_ceil(100 + u64::from(absorption)) as u32
}

/// Returns what to multiply an attack by that already contains the mastery.
pub fn passive_attack_factor(mastery_level: u8, passive_pct: f32) -> f32 {
    1.0 + passive_pct * PASSIVE_ATTACK_SHARE / (100.0 + f32::from(mastery_level))
}

#[test]
fn a_passive_adds_to_the_mastery_and_does_not_multiply_it() {
    assert_eq!(passive_attack_factor(0, 0.0), 1.0);
    assert_eq!(passive_attack_factor(0, 20.0), 1.0 + 0.2 * PASSIVE_ATTACK_SHARE);
    // 120 percent of the mastery and the share of 120 percent of the passive.
    assert!((2.2 * passive_attack_factor(120, 120.0) - (2.2 + 1.2 * PASSIVE_ATTACK_SHARE)).abs() < 0.001);
}

/// Times after which a Bloody Trap may explode. The skill holds 84545280, which is
/// 5, 10 and 15 in three bytes. That these are seconds and one is drawn is a guess.
pub const TRAP_FUSES_MS: [u32; 3] = [5_000, 10_000, 15_000];

/// Most of the full HP of a player that one Bloody Trap takes. The damage in the
/// data is made for monsters and would kill any player at once.
pub const TRAP_MOST_OF_A_PLAYER_PCT: u32 = 30;
