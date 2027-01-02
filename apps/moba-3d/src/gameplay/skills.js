// Differentiated 5-Class Skill Definitions + Directional Aiming Metadata + Summoner Spells.
// Skill 1 = "arrow" (directional piercing wave / skillshot)
// Skill 2 = "dash"  (displacement + 3D afterimages + ring slash + slow/shield)
// Skill 3 = "aoe"   (movable ground Bagua ultimate + aerial leap + multi-pillar knock-up + screen shake)

export const CLASS_SKILLS = {
  warrior: {
    s1: {
      name: "苍龙破",
      cd: 5.0,
      aimMode: "arrow",
      maxRange: 9.5,
      width: 1.35,
      baseDmg: 270,
      atkRatio: 1.15,
      color: 0x38e8ff,
      projSpeed: 21.0,
      pierce: true
    },
    s2: {
      name: "龙影突",
      cd: 7.5,
      aimMode: "dash",
      maxRange: 6.4,
      aoeRadius: 2.85,
      baseDmg: 225,
      atkRatio: 0.95,
      slowPct: 0.38,
      slowDur: 2.0,
      shield: 260,
      color: 0x22d3ee
    },
    s3: {
      name: "天降星陨",
      cd: 15.0,
      aimMode: "aoe",
      maxRange: 9.2,
      aoeRadius: 4.35,
      baseDmg: 480,
      atkRatio: 1.65,
      knockupDur: 0.78,
      leapToTarget: true,
      color: 0xf5d487
    }
  },
  assassin: {
    s1: {
      name: "影袭刃",
      cd: 4.4,
      aimMode: "arrow",
      maxRange: 8.8,
      width: 1.10,
      baseDmg: 295,
      atkRatio: 1.25,
      color: 0xc084fc,
      projSpeed: 24.5,
      pierce: true
    },
    s2: {
      name: "瞬狱步",
      cd: 6.2,
      aimMode: "dash",
      maxRange: 7.4,
      aoeRadius: 2.6,
      baseDmg: 255,
      atkRatio: 1.10,
      slowPct: 0.35,
      slowDur: 1.6,
      shield: 180,
      color: 0xa855f7
    },
    s3: {
      name: "幻影天诛",
      cd: 14.5,
      aimMode: "aoe",
      maxRange: 8.8,
      aoeRadius: 3.9,
      baseDmg: 540,
      atkRatio: 1.80,
      knockupDur: 0.62,
      leapToTarget: true,
      color: 0xe879f9
    }
  },
  mage: {
    s1: {
      name: "玄冰魄",
      cd: 4.2,
      aimMode: "arrow",
      maxRange: 10.8,
      width: 1.35,
      baseDmg: 310,
      atkRatio: 1.30,
      color: 0x38bdf8,
      projSpeed: 19.5,
      pierce: false
    },
    s2: {
      name: "霜华闪",
      cd: 8.0,
      aimMode: "dash",
      maxRange: 5.8,
      aoeRadius: 3.1,
      baseDmg: 240,
      atkRatio: 1.0,
      slowPct: 0.48,
      slowDur: 2.4,
      shield: 290,
      color: 0x7dd3fc
    },
    s3: {
      name: "九天星暴",
      cd: 15.5,
      aimMode: "aoe",
      maxRange: 11.0,
      aoeRadius: 4.7,
      baseDmg: 530,
      atkRatio: 1.75,
      knockupDur: 0.75,
      leapToTarget: false,
      color: 0x38e8ff
    }
  },
  marksman: {
    s1: {
      name: "穿云箭",
      cd: 4.5,
      aimMode: "arrow",
      maxRange: 11.5,
      width: 1.15,
      baseDmg: 285,
      atkRatio: 1.25,
      color: 0xfb923c,
      projSpeed: 26.0,
      pierce: true
    },
    s2: {
      name: "流火跃",
      cd: 7.8,
      aimMode: "dash",
      maxRange: 6.0,
      aoeRadius: 2.7,
      baseDmg: 210,
      atkRatio: 0.90,
      slowPct: 0.35,
      slowDur: 1.8,
      shield: 210,
      color: 0xf97316
    },
    s3: {
      name: "烈焰箭雨",
      cd: 15.0,
      aimMode: "aoe",
      maxRange: 11.4,
      aoeRadius: 4.5,
      baseDmg: 495,
      atkRatio: 1.65,
      knockupDur: 0.55,
      leapToTarget: false,
      color: 0xfacc15
    }
  },
  tank: {
    s1: {
      name: "震地波",
      cd: 5.2,
      aimMode: "arrow",
      maxRange: 8.2,
      width: 1.55,
      baseDmg: 245,
      atkRatio: 0.95,
      color: 0xfbbf24,
      projSpeed: 18.0,
      pierce: true
    },
    s2: {
      name: "玄武冲锋",
      cd: 7.2,
      aimMode: "dash",
      maxRange: 6.2,
      aoeRadius: 3.2,
      baseDmg: 235,
      atkRatio: 0.85,
      slowPct: 0.45,
      slowDur: 2.2,
      shield: 520,
      color: 0xf59e0b
    },
    s3: {
      name: "不动天罡",
      cd: 16.0,
      aimMode: "aoe",
      maxRange: 8.2,
      aoeRadius: 4.6,
      baseDmg: 440,
      atkRatio: 1.35,
      knockupDur: 1.05,
      leapToTarget: true,
      color: 0xf5d487
    }
  }
};

export const SUMMONER_SPELLS = {
  flash: {
    id: "flash",
    name: "闪现",
    cd: 25.0,
    dist: 6.2
  },
  heal: {
    id: "heal",
    name: "治疗",
    cd: 22.0,
    healBase: 480,
    healLevel: 38,
    speedBoostDur: 2.0
  },
  recall: {
    id: "recall",
    name: "回城",
    cd: 6.0,
    channelDur: 3.5
  }
};

export function getSkillSpec(classId, slotKey) {
  const kit = CLASS_SKILLS[classId] || CLASS_SKILLS.warrior;
  return kit[slotKey];
}
