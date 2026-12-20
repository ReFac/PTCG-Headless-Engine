//! Revision-pinned ability families shared across languages.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub enum Link {
    Pulse,
    FreezeHealing,
    BlockHealing,
    BenchSilence,
    TeamHealth,
    ArmorTeam,
    MetalArmor,
    StevenArmor,
    FightingBoost,
    FireBoost,
    SunBoost,
    BasicBoost,
    CynthiaBoost,
    HopBoost,
    DarkPower,
    BenchPath,
    NoEnergyRetreat,
    OpponentExRetreat,
    PsychicRetreat,
    WaterRetreat,
    PreventEx,
    FireGuard,
    BenchGuard,
    NoConfusion,
    EffectGuard,
    PoisonHit,
    BurnHit,
    LowHpLock,
    AceLock,
    NoCounterMove,
    LonelyGaze,
    ToolPenalty,
    TripleWeakness,
    BasicBounty,
    QuickEvolution,
    PartnerEvolution,
    SecondEvolution,
    ExEvolution,
    TherapyAttach,
    DrawOne,
    DrawToFive,
    Cycle,
    DrawDiscard,
    SwapTop,
    BottomDraw,
    BurnCost,
    ActiveHeal,
    EvolutionHeal,
    GrassHeal,
    SelfHeal,
    FindVenue,
    FindEvolution,
    FindCynthia,
    RecoverSmall,
    ForceSwitch,
    PsyDraw,
    RockHeal,
    Dynamo,
    Generator,
    HandCharge,
    FireFlow,
    WaterFlow,
    ElectricFlow,
    StoneArms,
    Trio,
    MetalMaker,
    DualEngine,
    TopDragon,
    TopThree,
    Dig,
    EvolveSwitch,
    EvolveHeal,
    EvolveSleep,
    EvolveConfuse,
    EvolveScatter,
    EvolveMove,
    EvolveAttach,
    DiscardSpecial,
    PurifyingSalt,
    ItemEmbargo,
    Insulator,
    Garden,
    HardShell,
    Scales,
    StickyWeb,
    ClearWave,
    TailArmor,
    BadWeather,
    EnthusiasticKing,
    Hustle,
    ExpandingBody,
    Lazy,
    RockArmor,
    CompoundEyes,
    Blessing,
    BigWeb,
    PrepWork,
    SphericalShield,
    AttackTax,
    Dodge,
    IronNutrition,
    ForestMiasma,
    CrimsonArmor,
    MetalBridge,
    GrowingTall,
    Echo,
    DoubleSleep,
    Bubbles,
    MagmaSurge,
    BoneCheer,
    SandStream,
    Mirage,
    ToxicSubjugation,
    MonkeyTrio,
    QuakingDemolition,
    Halloween,
    AngerPoint,
    RollOver,
    MimicBarrier,
    OhNoYouDont,
    Stagger,
    DestinyBurst,
    AdrenaPheromone,
    Counterattack,
    Sturdy,
    CustomTrap,
    Schooling,
    DarkPulse,
    Solidarity,
    CurlyWall,
    DustField,
    StaticPouch,
    Debut,
    AncientTentacles,
    MassiveBody,
    JetCruise,
    Tumbleweed,
    AncientLaw,
    MasterArts,
    MightyShell,
    ShatteringCrystal,
    FireFloat,
    PowerSaver,
    VoltFloat,
    RoyalCheer,
    MoonZone,
    PrimalKnowledge,
    ErodingCurse,
    StrikeBack,
    Tantrum,
    LastWord,
    AntiPlasma,
    CobaltCommand,
    Mycelium,
    Guts,
    RocketVeil,
    LuringLight,
    NightGate,
    Charge,
    SeethingSpirit,
    Showtime,
    SoothingFlower,
    Materials,
    StrangeBehavior,
    SoothingLight,
    FireOff,
    ZoomingDraw,
    Intimidate,
    Torrent,
    GoldenFlame,
    GuidingDance,
    Freedom,
    Teleport,
    Distort,
    RipeningCharge,
    Bouquet,
    MagneticAbsorption,
    TemptingLure,
    Waddle,
    Chains,
    Nurse,
    HummingHeal,
    PoisonBog,
    MammothHauler,
    Trade,
    ScaldingSteam,
    Reconstruction,
    RocketBrain,
    MysteriousComet,
    Slime,
    EchoingVision,
    LeftoverHunt,
    Electrogenesis,
    JourneyBond,
    RocketCall,
    PsychicVision,
    Hunt,
    StarGazing,
    FieryFighting,
    Teaser,
    RisingSun,
    ExplosiveEnergy,
    DinoCry,
    Snack,
    ShadowPower,
    ShiveryChill,
    SnowBurial,
    SuctionDraw,
    SuddenShearing,
    Bite,
    ReturnSupporter,
    ExpertHealing,
    Pillage,
    Spiky,
    MoonLore,
    InvitingWink,
    GreedyOrder,
    Flock,
    EntryChoice,
    TimeToChow,
    WaftingHeal,
    Messenger,
    FullBloom,
    BitingSpree,
    CarryIn,
    Stance,
    Glitter,
    AlloyBuild,
    DualType,
    Unnerve,
    HeroSpirit,
    Lifeboat,
    WideWall,
    AutoHeal,
    PoisonSac,
    SandHide,
    GlaringEyes,
    SlimeColony,
    NewMoon,
    LavaZone,
    Tachyon,
    EmergencySpin,
    ClawCounter,
    DeepMemory,
    StellarVeil,
    AssaultHunt,
    SwellingFlash,
    AlertSmoke,
    FarFlying,
    ThermalReactor,
    EmergencyCarry,
    LightningRod,
    DeepCatch,
    RescueBoat,
    FestivalLead,
    LuckyPrize,
    ZeroToHero,
    SolidShell,
    Genome,
    PreciousGift,
    Fettered,
    DualCore,
    Initialization,
    CursedLand,
    GoldCoffin,
    Buzzing,
    BoomDrum,
    TorrentialHeart,
    IncendiarySong,
    EmergencyEvolution,
    PrimalWing,
    BugTurbo,
    ToolRack,
    WildGrowth,
    LustrousAssist,
    RunErrand,
    CastOffShell,
    IntimidatingFang,
    Explosiveness,
    SolarTransfer,
    FallBackReload,
    PsychicDrawTwo,
    PsychicDrawThree,
    FragileHusk,
    EnergizedSteps,
    SpitefulSwirl,
    HaphazardHammer,
    ExcitedTurbo,
    ThickFat,
    MultiAdapter,
    SwirlingProse,
    SandyFlapping,
    ShadowyConcealment,
    ExcitedPower,
    SinisterSurge,
    ExcitedHeal,
    ExcitedDash,
    Holes,
    DoubleType,
    MultiplyingCocoon,
    SupremeOverlord,
    BoisterousWind,
    LethargicCharge,
    LovelyFragrance,
    AlluringWings,
    FrilledGenerator,
    GatheringBlossoms,
    BubbleGathering,
    SnipersEye,
    SkyHunt,
    WashOut,
    TundraWall,
    LuminousWing,
    ScentCollection,
    TyrannicallyGutsy,
    InfiniteShadow,
    LastDitchCatch,
    GrandWing,
    FlaringMagic,
    MortalShuriken,
    SynchroPulse,
    SpitefulEvolution,
    NighttimeManeuvers,
    StartlingDrop,
    MetalRoad,
    SlimySliding,
    NeedlyArmor,
    PhotonCord,
    HideSneak,
    BindingFlame,
    DestructiveHeadbutting,
    AncientBulwark,
    CallBuddy,
    BuddyBoost,
    DeepSeaDraw,
    IncarnateSolidarity,
    RestrictedActivation,
    HighDensityArmor,
    MaternalCall,
    EnergizingPresent,
    CottonyCarrier,
    RulersRoar,
    ExcitedDive,
    PrincessCurtain,
}
impl Link {
    pub fn activated(self) -> bool {
        use Link::*;
        matches!(
            self,
            RunErrand
                | SolarTransfer
                | ExcitedTurbo
                | SinisterSurge
                | ExcitedHeal
                | ExcitedDash
                | BoisterousWind
                | LethargicCharge
                | LovelyFragrance
                | AlluringWings
                | FrilledGenerator
                | GatheringBlossoms
                | BubbleGathering
                | SkyHunt
                | WashOut
                | ScentCollection
                | GrandWing
                | FlaringMagic
                | MortalShuriken
                | SpitefulEvolution
                | NighttimeManeuvers
                | DestructiveHeadbutting
                | CallBuddy
                | BuddyBoost
                | DeepSeaDraw
                | MaternalCall
                | EnergizingPresent
                | TherapyAttach
                | DrawOne
                | DrawToFive
                | Cycle
                | DrawDiscard
                | SwapTop
                | BottomDraw
                | BurnCost
                | ActiveHeal
                | EvolutionHeal
                | GrassHeal
                | SelfHeal
                | FindVenue
                | FindEvolution
                | FindCynthia
                | RecoverSmall
                | ForceSwitch
                | PsyDraw
                | RockHeal
                | Dynamo
                | Generator
                | HandCharge
                | FireFlow
                | WaterFlow
                | ElectricFlow
                | StoneArms
                | Trio
                | MetalMaker
                | DualEngine
                | TopDragon
                | TopThree
                | BugTurbo
                | PrimalWing
                | EmergencyEvolution
                | IncendiarySong
                | TorrentialHeart
                | BoomDrum
                | ShiveryChill
                | ShadowPower
                | Snack
                | DinoCry
                | ExplosiveEnergy
                | RisingSun
                | Teaser
                | FieryFighting
                | StarGazing
                | Hunt
                | PsychicVision
                | RocketCall
                | JourneyBond
                | Electrogenesis
                | LeftoverHunt
                | EchoingVision
                | Slime
                | MysteriousComet
                | RocketBrain
                | Reconstruction
                | ScaldingSteam
                | Trade
                | MammothHauler
                | PoisonBog
                | HummingHeal
                | Nurse
                | Chains
                | Waddle
                | TemptingLure
                | MagneticAbsorption
                | Bouquet
                | RipeningCharge
                | Distort
                | Teleport
                | Freedom
                | GuidingDance
                | GoldenFlame
                | Torrent
                | Intimidate
                | ZoomingDraw
                | FireOff
                | SoothingLight
                | StrangeBehavior
                | Materials
                | SoothingFlower
                | Showtime
                | SeethingSpirit
                | Charge
                | NightGate
                | LuringLight
        )
    }
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Self::SolarTransfer
                | Self::ExcitedTurbo
                | Self::BubbleGathering
                | Self::WashOut
                | Self::ElectricFlow
                | Self::FireFlow
                | Self::WaterFlow
                | Self::FireOff
                | Self::StrangeBehavior
                | Self::RocketBrain
        )
    }
}
