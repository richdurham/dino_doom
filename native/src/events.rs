#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfxKind {
    Swish(i8),      // -1 left, +1 right
    Step(u8, i8),   // surface: 0=grass, 1=shallow water, 2=ash, 3=stone/tile, 4=iron/plate; side -1/+1
    Splash(bool),   // true = entering deep water
    Surge,
    Claw,
    Bite,
    Chomp(bool),    // true = punished double damage
    Hit,
    Armor,          // deflected off armored scales/horns
    Tell(usize),    // voice id 0..=7
    Pounce,
    Parry,
    Scare,
    Hurt,
    LavaBurn,
    Pick,
    Big,
    HeartContainer,
    StarContainer,
    BoneKey,
    StarRefill,
    RoarReady,
    ExitOpen,
    Door,
    DoorClose,
    DoorLocked,
    Roar,
    Inhale(u32),    // duration in ms
    SpinoRoar,
    KingRoar,
    KingStomp,
    Dizzy,
    DinoSnap,
    Flame(u32),     // duration in ms
    Charge,
    Cannon,
    Growl(usize),   // voice id 0..=7
    Bonk,
    Lose,
    Win,
    TallyTick(u8),  // rising pitch step 0..=15
    TallyRow(bool), // true = positive chime, false = penalty drop
    RankSlam(u8),   // 0=S, 1=A, 2=B, 3=C, 4=D
    NewBest,
    UiMove,
    UiConfirm,
    UiBack,
}

#[derive(Debug, Clone)]
pub enum AudioEvent {
    Sfx(SfxKind),
    DinoSfx { dino_id: u32, x: f32, y: f32, kind: SfxKind },
    Rumble { weak: f32, strong: f32, ms: u32 },
}
