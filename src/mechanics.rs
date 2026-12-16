//! Closed vocabulary. Card text with no registered effect stays outside the pool.
use serde::Serialize;
macro_rules! registry {
    ($name:ident { $($tag:ident => $label:literal),+ $(,)? } $(, $extra:ident($ty:ty))*) => {
        #[derive(Clone,Copy,PartialEq,Eq,Debug,Serialize)]
        pub enum $name { $($tag),+ $(, $extra($ty))* }
        impl $name {
            pub fn from_name(s:&str)->Option<Self>{
                match s { $($label=>Some(Self::$tag),)+ _=>None }
            }
        }
    }
}
registry!(Tool {
CoreMemory=>"Core Memory",
Adversity=>"Adversity Policy",
Backtrack=>"Backtrack Badge",
Tremendous=>"Tremendous Bomb",
RayCap=>"Mega Rayquaza Cap",
Payapa=>"福禄果",
Survival=>"幸存锻炼器",
Crisis=>"招式学习器 临危一击",
Babiri=>"霹霹果",
Fan=>"手持循环扇",
Ambush=>"招式学习器 暗中奇袭",
Glass=>"力之沙漏",
Colbur=>"刺耳果",
Patrol=>"巡逻帽",
Haban=>"莓榴果",
Baton=>"沉重接力棒",
Bomb=>"豪华炸弹",
Hypnotizer=>"火箭队的催眠装置",
Fluorite=>"招式学习器 萤石",
Choice=>"讲究腰带",
Pearl=>"莉莉艾的珍珠",
Passho=>"千香果",
LuxCape=>"豪华斗篷",
Punch=>"复仇拳箱",
Duster=>"咒术掸子",
Occa=>"巧可果",
Goggles=>"安全护目镜",
Hope=>"希望护身符",
    Cape=>"英雄斗篷",
    Board=>"紧急滑板",
    GravityGem=>"重力之玉",
    CounterGain=>"反击增幅器",
    HopBand=>"赫普的讲究头带",
    CynthiaWeight=>"竹兰的力量负重",
    Brave=>"英勇手镯",
    BigBalloon=>"大气球",
    Vitality=>"活力头带",
    DefianceBand=>"不服输头带",
    DefianceVest=>"不服输背心",
    RockPlate=>"岩石胸甲",
    Future=>"驱劲能量 未来",
    Helmet=>"凸凸头盔",
    LuckyHelmet=>"幸运头盔",
    Leftovers=>"吃剩的东西",
    DarkHelmet=>"Punk Helmet",
    Sacred=>"Sacred Charm",
    LightBall=>"Light Ball",
    ThickScale=>"Thick Scale",
    CustomVest=>"Custom Vest",
    Evolution=>"招式学习器 进化",Devolution=>"招式学习器 退化",Turbo=>"招式学习器 能量涡轮",Share=>"学习装置",
    Charm=>"勇气护符", Balloon=>"气球", Band=>"坚硬束带", Belt=>"极限腰带",
    Crystal=>"璀璨结晶", Mochi=>"锁链粘糕", Ancient=>"驱劲能量 古代"
});
registry!(Stadium {
VitalForest=>"Forest of Vitality",
Garden=>"Mystery Garden",
Ruins=>"Risky Ruins",
Surfing=>"Surfing Beach",
Cage=>"Battle Cage",
Valley=>"Dizzying Valley",
Mine=>"Nighttime Mine",
Lumiose=>"Lumiose City",
Ange=>"Ange Floette",
Prism=>"Prism Tower",
Quarry=>"Fossil Quarry",
Pyroduct=>"Legendary Pyroduct",
Summit=>"Legendary Summit",
Trench=>"Legendary Trench",
    Academy=>"夜间学院", Mesagoza=>"桌台市", GrandTree=>"伟大巨树",
    SnowMountain=>"灾祸雪山", CyclingRoad=>"自行车道", MoonlitHill=>"月光之丘",
    Lively=>"振奋竞技场",
    Postwick=>"化朗镇",
    Castle=>"N的城堡",
    Granite=>"石之洞窟",
    Festival=>"祭典会场",
    Jungle=>"危险密林",
    Metal=>"全金属实验室",
    Paradise=>"乐园度假地",
    Practice=>"练习室",
    Beach=>"海滩场地",
    Wasteland=>"灾祸荒野",
    League=>"宝可梦联盟总部",
    Center=>"公民馆",
    Neutral=>"中立中心",
    Factory=>"火箭队的工厂",
    Fanfare=>"庆祝开场乐",
    Tower=>"阻碍之塔", Gravity=>"重力山", Mall=>"城镇百货", Town=>"深钵镇",
    Watch=>"火箭队的监视塔", Gym=>"尖钉镇道馆", City=>"酿光市", Cavern=>"零之大空洞"
});
registry!(Power {
JawFossil=>"Intimidating Jaw",SailFossil=>"Protective Sail",ArmorFossil=>"Protective Armor",
RootFossil=>"根状束缚", HelixFossil=>"贝壳潮漩", AmberFossil=>"琥珀守护",
    Fairy=>"妖精领域",Flutter=>"暗夜振翼",Sea=>"海之咒术",Flower=>"花之纱幔",Thorns=>"炸裂针刺",
    Marnie=>"庞克泵感", Infernal=>"烈炎支配",Metal=>"金属信号",Motor=>"轰鸣引擎",Attract=>"揽客",
    Tandem=>"串联装置", Skyline=>"天际线", Restart=>"再起动", Blood=>"老练招式",
    Squawk=>"英武重抽", DrawKo=>"化危为吉", Magnet=>"过量放电", Fan=>"风扇呼唤",
    Blower=>"强力吹风机", Recon=>"侦察指令", Embrace=>"精神拥抱", MoveDamage=>"亢奋脑力",
    Teal=>"碧草之舞", Frost=>"冻结帷幕", Poison=>"烈毒粉尘", Damp=>"湿气", Insomnia=>"不眠",
    Veil=>"闪焰之幕", Bomb=>"咒怨炸弹", Jewels=>"寻找宝石", Hawk=>"飞身入场",
    PrizeFlip=>"奇迹之吻", Guard=>"础石之姿", Lock=>"恶作剧之锁", Transfer=>"幸福切换",
    Recycle=>"逃跑抽取", Replace=>"变身启动", Intercept=>"快速游标",
    Rainbow=>"虹色因子", Rush=>"突进进化", Quick=>"音速搜索", Coin=>"嘉奖硬币"
},Armor(u16),Reflect(u16),FirstAid(u16),Link(crate::links::Link));

impl Power {
    /// Only abilities that create a selectable Power action can have an
    /// experimental activation gate. Passive suppression is evaluated first.
    pub fn activated(self) -> bool {
        use Power::*;
        if let Link(l) = self {
            return l.activated();
        }
        matches!(
            self,
            FirstAid(_)
                | Recycle
                | Replace
                | Transfer
                | Tandem
                | Restart
                | Squawk
                | DrawKo
                | Magnet
                | Fan
                | Blower
                | Attract
                | Motor
                | Recon
                | Coin
                | Quick
                | Metal
                | Embrace
                | MoveDamage
                | Teal
                | Poison
                | Bomb
        )
    }
}
