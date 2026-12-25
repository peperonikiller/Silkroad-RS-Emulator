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
