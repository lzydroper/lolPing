//! Single source of truth for bundled pings, emotes, and default sprays.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PingLook {
    pub icon: &'static str,
    pub art: &'static [&'static str],
    pub color: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PingDef {
    pub id: &'static str,
    pub name_en: &'static str,
    pub name_zh: &'static str,
    pub sound: &'static str,
    pub normal: PingLook,
    pub colorblind: PingLook,
}

impl PingDef {
    pub fn look(&self, colorblind: bool) -> PingLook {
        if colorblind {
            self.colorblind
        } else {
            self.normal
        }
    }
}

pub const TICK_SOUND: &str = "button";
pub const FALLBACK_TEXTURE: &str = "pingwheel_basicpingrender";

pub const ALL_PINGS: &[PingDef] = &[
    PingDef {
        id: "danger",
        name_en: "Danger",
        name_zh: "撤退",
        sound: "SRP_12",
        normal: PingLook {
            icon: "pingwheel_retreatrender",
            art: &["pingwheel_retreatrender"],
            color: 0xFF3B55,
        },
        colorblind: PingLook {
            icon: "retreat_cb_128x128",
            art: &["retreat_cb_128x128"],
            color: 0xFC49C3,
        },
    },
    PingDef {
        id: "push",
        name_en: "Push",
        name_zh: "推进",
        sound: "SRP_9",
        normal: PingLook {
            icon: "pingwheel_pushrender",
            art: &["pingwheel_pushrender"],
            color: 0x35D27A,
        },
        colorblind: PingLook {
            icon: "push_cb_128x128",
            art: &["push_cb_128x128"],
            color: 0x6BE739,
        },
    },
    PingDef {
        id: "omw",
        name_en: "On My Way",
        name_zh: "正在路上",
        sound: "OnMyWay",
        normal: PingLook {
            icon: "omw_cyan",
            art: &["omw_cyan"],
            color: 0x2E8BFF,
        },
        colorblind: PingLook {
            icon: "omw",
            art: &["omw"],
            color: 0x2E80FF,
        },
    },
    PingDef {
        id: "allin",
        name_en: "All In",
        name_zh: "全力进攻",
        sound: "SRP_4",
        normal: PingLook {
            icon: "png_all_in",
            art: &["pingwheel_allin_render_01", "pingwheel_allin_render_02"],
            color: 0xF2B320,
        },
        colorblind: PingLook {
            icon: "all_in",
            art: &[
                "pingwheel_allin_render_01_cb",
                "pingwheel_allin_render_02_cb",
            ],
            color: 0xECE318,
        },
    },
    PingDef {
        id: "assist",
        name_en: "Assist Me",
        name_zh: "协助我",
        sound: "ComeHere",
        normal: PingLook {
            icon: "png_assist_me_128x128",
            art: &["png_assist_me_128x128"],
            color: 0x35D27A,
        },
        colorblind: PingLook {
            icon: "assist_me",
            art: &["assist_me"],
            color: 0x6BE739,
        },
    },
    PingDef {
        id: "needvision",
        name_en: "Need Vision",
        name_zh: "需要视野",
        sound: "SRP_7",
        normal: PingLook {
            icon: "mt11_18_vision",
            art: &["mt11_18_vision"],
            color: 0x35D27A,
        },
        colorblind: PingLook {
            icon: "need_vision",
            art: &["need_vision"],
            color: 0x6BE739,
        },
    },
    PingDef {
        id: "missing",
        name_en: "Enemy Missing",
        name_zh: "敌人不见了",
        sound: "MIA",
        normal: PingLook {
            icon: "png_enemymissing_128x128",
            art: &["png_enemymissing_128x128"],
            color: 0xF2C518,
        },
        colorblind: PingLook {
            icon: "enemy_missing",
            art: &["enemy_missing"],
            color: 0xECE318,
        },
    },
    PingDef {
        id: "enemyvision",
        name_en: "Enemy Vision",
        name_zh: "敌方视野",
        sound: "AreaIsWarded",
        normal: PingLook {
            icon: "pingwheel_enemyvisionrender",
            art: &["pingwheel_enemyvisionrender"],
            color: 0xFF3B55,
        },
        colorblind: PingLook {
            icon: "enemy_vision",
            art: &["enemy_vision"],
            color: 0xFC49C3,
        },
    },
    PingDef {
        id: "generic",
        name_en: "Generic",
        name_zh: "通用信号",
        sound: "Base",
        normal: PingLook {
            icon: "pingwheel_basicpingrender",
            art: &["pingwheel_basicpingrender"],
            color: 0x2E8BFF,
        },
        colorblind: PingLook {
            icon: "genericping_cb_128x128",
            art: &["genericping_cb_128x128"],
            color: 0x2E80FF,
        },
    },
    PingDef {
        id: "bait",
        name_en: "Bait",
        name_zh: "诱饵",
        sound: "SRP_11",
        normal: PingLook {
            icon: "pingwheel_baitrender",
            art: &["pingwheel_baitrender"],
            color: 0xEFBC12,
        },
        colorblind: PingLook {
            icon: "bait_cb",
            art: &["bait_cb"],
            color: 0xECE318,
        },
    },
    PingDef {
        id: "visioncleared",
        name_en: "Vision Cleared",
        name_zh: "视野已清",
        sound: "SRP_6",
        normal: PingLook {
            icon: "pingwheel_visionclearedrender",
            art: &["pingwheel_visionclearedrender"],
            color: 0x2B80FF,
        },
        colorblind: PingLook {
            icon: "vision_cleared",
            art: &["vision_cleared"],
            color: 0x2E80FF,
        },
    },
    PingDef {
        id: "missingflip",
        name_en: "Upside-down Missing",
        name_zh: "倒问号",
        sound: "MIA",
        normal: PingLook {
            icon: "enemy_missing_flipped",
            art: &["enemy_missing_flipped"],
            color: 0xF2C518,
        },
        colorblind: PingLook {
            icon: "enemy_missing_flipped_cb",
            art: &["enemy_missing_flipped_cb"],
            color: 0xECE318,
        },
    },
    PingDef {
        id: "caution",
        name_en: "Caution",
        name_zh: "小心",
        sound: "GetBack",
        normal: PingLook {
            icon: "caution_mark",
            art: &["caution_mark"],
            color: 0xF2B320,
        },
        colorblind: PingLook {
            icon: "caution_mark_cb",
            art: &["caution_mark_cb"],
            color: 0xECE318,
        },
    },
];

pub fn ping_by_id(id: &str) -> Option<&'static PingDef> {
    ALL_PINGS.iter().find(|p| p.id == id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmoteDef {
    pub slug: &'static str,
    pub name_en: &'static str,
    pub name_zh: &'static str,
}

pub const ALL_EMOTES: &[EmoteDef] = &[
    EmoteDef { slug: "facepalm", name_en: "Facepalm", name_zh: "捂脸" },
    EmoteDef { slug: "unworthy", name_en: "Unworthy", name_zh: "弱爆" },
    EmoteDef { slug: "unworthy_cn", name_en: "Unworthy (CN)", name_zh: "弱爆（文字版）" },
    EmoteDef { slug: "poro_snax", name_en: "Poro Snax", name_zh: "魄罗佳肴" },
    EmoteDef { slug: "sad_kitten", name_en: "Sad Kitten", name_zh: "悲伤猫咪" },
    EmoteDef { slug: "cheeky_poro", name_en: "Cheeky Poro", name_zh: "调皮魄罗" },
    EmoteDef { slug: "angry_kitty", name_en: "Angry Kitty", name_zh: "我生气了！" },
    EmoteDef { slug: "gg_heart", name_en: "GG <3", name_zh: "精彩的对局 <3" },
    EmoteDef { slug: "bee_happy", name_en: "Bee Happy", name_zh: "小蜜蜂 高兴" },
    EmoteDef { slug: "bee_mad", name_en: "Bee Mad", name_zh: "小蜜蜂 疯狂" },
    EmoteDef { slug: "bee_sad", name_en: "Bee Sad", name_zh: "小蜜蜂 悲伤" },
    EmoteDef { slug: "snoozy_poro", name_en: "Snoozy Poro", name_zh: "打盹魄罗" },
    EmoteDef { slug: "wahaha", name_en: "Wahaha", name_zh: "笑哭我了" },
    EmoteDef { slug: "omg_love_it", name_en: "OMG I love it", name_zh: "我的天，爱死它了" },
    EmoteDef { slug: "poro_ride", name_en: "Poro Ride", name_zh: "溜了溜了" },
    EmoteDef { slug: "dont_make_me_laugh", name_en: "Don't Make Me Laugh", name_zh: "xswl" },
    EmoteDef { slug: "woah_dizzy", name_en: "Woah…Dizzy", name_zh: "晕晕" },
    EmoteDef { slug: "haha_hilarious", name_en: "Haha HILARIOUS", name_zh: "哈哈笑死" },
    EmoteDef { slug: "gasp", name_en: "Gasp!", name_zh: "倒吸一口凉气！" },
    EmoteDef { slug: "super_approved", name_en: "Super-Approved", name_zh: "超赞的" },
    EmoteDef { slug: "pain", name_en: "PaiN…", name_zh: "强颜欢笑" },
    EmoteDef { slug: "laughing_out_loud", name_en: "Laughing Out LOUD", name_zh: "哈哈哈" },
    EmoteDef { slug: "hats_off", name_en: "Hat's Off", name_zh: "脱帽致意" },
    EmoteDef { slug: "call_me", name_en: "Call Me!", name_zh: "双击666！" },
    EmoteDef { slug: "think_about_it", name_en: "Think About It", name_zh: "脑子是个好东西" },
    EmoteDef { slug: "unimpressed", name_en: "Unimpressed", name_zh: "凡人！" },
    EmoteDef { slug: "did_you_just", name_en: "Did You Just?", name_zh: "我太难了！" },
    EmoteDef { slug: "nice_try", name_en: "Nice Try", name_zh: "棒棒哒" },
    EmoteDef { slug: "nice", name_en: "Nice", name_zh: "干得漂亮" },
    EmoteDef { slug: "despair", name_en: "Despair", name_zh: "呜呜呜---" },
    EmoteDef { slug: "does_not_compute", name_en: "Does Not Compute", name_zh: "无法求解" },
    EmoteDef { slug: "come_at_me", name_en: "Come at Me", name_zh: "放马过来" },
    EmoteDef { slug: "how_could_you", name_en: "How Could You", name_zh: "你怎能这样" },
    EmoteDef { slug: "scout_approved", name_en: "Scout-Approved", name_zh: "提莫说很好" },
    EmoteDef { slug: "maybe_next_time", name_en: "Maybe Next Time", name_zh: "也许下次" },
    EmoteDef { slug: "okay", name_en: "Okay", name_zh: "OK" },
    EmoteDef { slug: "good_job_buddy", name_en: "Good Job, Buddy!", name_zh: "干得好，伙计！" },
    EmoteDef { slug: "teamwork", name_en: "Teamwork!", name_zh: "团队协作！" },
    EmoteDef { slug: "i_will_destroy_you", name_en: "I will destroy you", name_zh: "你瞅啥？" },
    EmoteDef { slug: "not_today", name_en: "Not Today!", name_zh: "没门！" },
    EmoteDef { slug: "oh", name_en: "Oh...", name_zh: "大受震撼" },
    EmoteDef { slug: "come_again", name_en: "Come again?", name_zh: "一脸问号" },
    EmoteDef { slug: "magpie_oopsie", name_en: "Magpie Oopsie", name_zh: "雀实有问题" },
    EmoteDef { slug: "such_foolishness", name_en: "Such Foolishness", name_zh: "如此愚蠢" },
];

pub fn emote_by_slug(slug: &str) -> Option<&'static EmoteDef> {
    ALL_EMOTES.iter().find(|e| e.slug == slug)
}

pub const SPRAY_SOUND: &str = "spray_hiss";
pub const SPRAY_ERASE_SOUND: &str = "spray_erase";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinSprayDef {
    pub id: &'static str,
    pub name_zh: &'static str,
    /// Relative path inside `assets/` (e.g. `"sprays/val_revive_jett.png"`).
    pub asset_rel: &'static str,
    pub sound: &'static str,
    /// Signature VALORANT aerosol mist / accent color (0xRRGGBB).
    pub color: u32,
}

pub const BUILTIN_SPRAYS: &[BuiltinSprayDef] = &[
    BuiltinSprayDef {
        id: "val_revive_jett",
        name_zh: "复活我，捷风！",
        asset_rel: "sprays/val_revive_jett.png",
        sound: SPRAY_SOUND,
        color: 0x38BDF8,
    },
    BuiltinSprayDef {
        id: "val_clutch",
        name_zh: "拿下！",
        asset_rel: "sprays/val_clutch.png",
        sound: SPRAY_SOUND,
        color: 0xFF4655,
    },
    BuiltinSprayDef {
        id: "val_nice_try",
        name_zh: "打得不错",
        asset_rel: "sprays/val_nice_try.png",
        sound: SPRAY_SOUND,
        color: 0x17E5B4,
    },
    BuiltinSprayDef {
        id: "val_laugh_cry",
        name_zh: "笑哭了",
        asset_rel: "sprays/val_laugh_cry.png",
        sound: SPRAY_SOUND,
        color: 0xFACC15,
    },
    BuiltinSprayDef {
        id: "val_tears_like",
        name_zh: "含泪点赞",
        asset_rel: "sprays/val_tears_like.png",
        sound: SPRAY_SOUND,
        color: 0x60A5FA,
    },
    BuiltinSprayDef {
        id: "val_rich",
        name_zh: "有钱爆了",
        asset_rel: "sprays/val_rich.png",
        sound: SPRAY_SOUND,
        color: 0x10B981,
    },
    BuiltinSprayDef {
        id: "val_kick_weak",
        name_zh: "不强就踢",
        asset_rel: "sprays/val_kick_weak.png",
        sound: SPRAY_SOUND,
        color: 0xFF4655,
    },
    BuiltinSprayDef {
        id: "val_error_chicken",
        name_zh: "报错鸡",
        asset_rel: "sprays/val_error_chicken.png",
        sound: SPRAY_SOUND,
        color: 0xF59E0B,
    },
    BuiltinSprayDef {
        id: "val_hang_in_cat",
        name_zh: "坚持住！小猫",
        asset_rel: "sprays/val_hang_in_cat.png",
        sound: SPRAY_SOUND,
        color: 0xFB7185,
    },
    BuiltinSprayDef {
        id: "val_sova_snack",
        name_zh: "是猎枭不是夜宵",
        asset_rel: "sprays/val_sova_snack.png",
        sound: SPRAY_SOUND,
        color: 0x38BDF8,
    },
    BuiltinSprayDef {
        id: "val_walk_dont_run",
        name_zh: "用走的，不要跑",
        asset_rel: "sprays/val_walk_dont_run.png",
        sound: SPRAY_SOUND,
        color: 0xFF4655,
    },
    BuiltinSprayDef {
        id: "val_valorant_logo",
        name_zh: "无畏契约",
        asset_rel: "sprays/val_valorant_logo.png",
        sound: SPRAY_SOUND,
        color: 0xFF4655,
    },
    BuiltinSprayDef {
        id: "val_wingman_dance",
        name_zh: "皮蛋萌舞",
        asset_rel: "sprays/val_wingman_dance.png",
        sound: SPRAY_SOUND,
        color: 0xA855F7,
    },
    BuiltinSprayDef {
        id: "val_good_boy",
        name_zh: "乖狗狗",
        asset_rel: "sprays/val_good_boy.png",
        sound: SPRAY_SOUND,
        color: 0x17E5B4,
    },
    BuiltinSprayDef {
        id: "val_cool_explosion",
        name_zh: "勿看爆炸",
        asset_rel: "sprays/val_cool_explosion.png",
        sound: SPRAY_SOUND,
        color: 0xF97316,
    },
    BuiltinSprayDef {
        id: "val_box_cat",
        name_zh: "纸箱小猫",
        asset_rel: "sprays/val_box_cat.png",
        sound: SPRAY_SOUND,
        color: 0xFBBF24,
    },
];

pub fn builtin_spray_by_id(id: &str) -> Option<&'static BuiltinSprayDef> {
    if let Some(found) = BUILTIN_SPRAYS.iter().find(|s| s.id == id) {
        return Some(found);
    }
    // Seamless upgrade mapping from earlier placeholder spray IDs
    let mapped = match id {
        "default_missing" => "val_revive_jett",
        "spray_facepalm" => "val_laugh_cry",
        "spray_unworthy_cn" => "val_kick_weak",
        "spray_gg_heart" => "val_clutch",
        "spray_bee_happy" => "val_wingman_dance",
        "spray_bait" => "val_good_boy",
        _ => return None,
    };
    BUILTIN_SPRAYS.iter().find(|s| s.id == mapped)
}
