// Fixed 60Hz Deterministic Combat Core (Accumulator dt = 1/60, max 3 steps/frame, Zero-GC pools).
// Implements: 5v5 & 10v10 modes, circle collision separation, armor/crit damage formula,
// bush stealth & reveal, Honor-of-Kings tower aggro transfer + warning chime,
// 1..15 XP/Gold leveling, First Blood -> Penta Kill / Aced broadcasts, and Crystal Victory/Defeat.
import { FOUNTAIN_DEFS, STRUCTURE_DEFS, distToLane, laneCenterZ } from "../engine/arena.js";
import { BatchedBlobShadowRenderer, BatchedHeroRenderer, BatchedMinionRenderer, CLASS_ORDER, HERO_CLASSES, HeroRig } from "../engine/character.js";
import { updateHeroAI, updateMinionAI } from "./ai.js";
import { SUMMONER_SPELLS, getSkillSpec } from "./skills.js";

const MAX_PROJECTILES = 96;
const MAX_DELAYED_STRIKES = 28;
const MAX_MINION_POOL = 96;

const MULTIKILL_TITLES = [
  "",
  "击杀敌方英雄！",
  "二连击破 DOUBLE KILL!",
  "三连决胜 TRIPLE KILL!",
  "四连超凡 QUADRA KILL!",
  "五连绝世 PENTA KILL!"
];

export class CombatWorld {
  constructor(scene, arena, vfx, sfx, hud) {
    this.scene = scene;
    this.arena = arena;
    this.vfx = vfx;
    this.sfx = sfx;
    this.hud = hud;

    this.teamSize = 5; // 5 = 5v5 standard, 10 = 10v10 stress test (§6 M3)
    this.matchTime = 0;
    this.waveTimer = 1.5; // Spawn first wave almost immediately so action begins right away!
    this.waveCount = 0;
    this.firstBloodTaken = false;
    this.matchResult = null; // null | "victory" | "defeat"

    this.blueKills = 0;
    this.redKills = 0;

    this.heroes = [];
    this.player = null;
    this.playerClassIdx = 0;

    this.structures = [];
    this.minions = [];
    this._nextMinionId = 1;
    for (let i = 0; i < MAX_MINION_POOL; i++) {
      this.minions.push({
        id: 0,
        active: false,
        alive: false,
        isMinion: true,
        isCaster: false,
        team: 0,
        x: 0,
        z: 0,
        groundY: 0,
        airborneY: 0,
        airborneVel: 0,
        airborneTimer: 0,
        facing: 0,
        radius: 0.48,
        moveSpeed: 3.9,
        attackRange: 1.45,
        hp: 450,
        maxHp: 450,
        atk: 45,
        armor: 15,
        cdAtk: 0,
        attackAnim: 0,
        moving: false,
        laneSlotZ: 0
      });
    }

    this.heroRenderer = new BatchedHeroRenderer(this.scene);
    this.minionRenderer = new BatchedMinionRenderer(this.scene);
    this.blobShadows = new BatchedBlobShadowRenderer(this.scene);

    // Pre-allocated projectile pool (Zero GC)
    this.projectiles = [];
    for (let i = 0; i < MAX_PROJECTILES; i++) {
      this.projectiles.push({
        active: false,
        kind: "bolt", // "bolt" | "orb" | "wave" | "tower"
        team: 0,
        owner: null,
        homingTarget: null,
        x: 0, y: 1, z: 0,
        vx: 0, vy: 0, vz: 0,
        speed: 18,
        radius: 0.45,
        dmg: 100,
        pierce: false,
        hitMask: 0,
        age: 0,
        maxAge: 1.2,
        roll: 0,
        color: 0x38e8ff
      });
    }

    // Pre-allocated delayed AoE strikes (for Ult Starfall multi-pillar slams & airborne landing)
    this.delayedStrikes = [];
    for (let i = 0; i < MAX_DELAYED_STRIKES; i++) {
      this.delayedStrikes.push({
        active: false,
        timer: 0,
        team: 0,
        caster: null,
        x: 0,
        z: 0,
        radius: 4.0,
        dmg: 300,
        knockupDur: 0,
        shake: 0,
        color: 0xf5d487
      });
    }

    this.initMatch(5, "warrior");
  }

  initMatch(teamSize = this.teamSize, playerClassId = CLASS_ORDER[this.playerClassIdx]) {
    // Dispose old hero rigs cleanly
    for (let i = 0; i < this.heroes.length; i++) {
      this.heroes[i].rig.dispose();
    }
    this.heroes.length = 0;

    this.teamSize = teamSize;
    this.matchTime = 0;
    this.waveTimer = 1.2;
    this.waveCount = 0;
    this.firstBloodTaken = false;
    this.matchResult = null;
    this.blueKills = 0;
    this.redKills = 0;

    for (let i = 0; i < this.minions.length; i++) {
      this.minions[i].active = false;
      this.minions[i].alive = false;
    }
    for (let i = 0; i < this.projectiles.length; i++) {
      this.projectiles[i].active = false;
    }
    for (let i = 0; i < this.delayedStrikes.length; i++) {
      this.delayedStrikes[i].active = false;
    }

    // Reset structures
    this.structures.length = 0;
    for (let i = 0; i < STRUCTURE_DEFS.length; i++) {
      const d = STRUCTURE_DEFS[i];
      this.structures.push({
        ...d,
        isStructure: true,
        alive: true,
        hp: d.maxHp,
        cdAtk: 0,
        lockedTarget: null,
        aggroLockTimer: 0
      });
    }

    // Spawn 5v5 or 10v10 heroes across all 5 classes
    this.playerClassIdx = Math.max(0, CLASS_ORDER.indexOf(playerClassId));
    for (let team = 0; team <= 1; team++) {
      const f = FOUNTAIN_DEFS[team];
      const teamDir = team === 0 ? 1 : -1;
      for (let slot = 0; slot < teamSize; slot++) {
        const isPlayer = team === 0 && slot === 0;
        const clsId = isPlayer ? playerClassId : CLASS_ORDER[slot % CLASS_ORDER.length];
        const cls = HERO_CLASSES[clsId];

        // Stagger initial positions slightly forward along lane so combat starts fast!
        const forwardStart = isPlayer ? 17.5 : (14.5 + (slot % 5) * 1.9);
        const lateral = ((slot % 5) - 2) * 1.65;
        const sx = f.x + teamDir * forwardStart;
        const sz = laneCenterZ(sx) + lateral;

        const rig = new HeroRig(this.scene, clsId, team, isPlayer);
        const hero = {
          id: team * 100 + slot + 1,
          isHero: true,
          isPlayer,
          team,
          slot,
          classId: clsId,
          name: isPlayer ? cls.title : (team === 0 ? "蓝·" : "红·") + cls.role + (slot >= 5 ? "II" : ""),
          rig,

          x: sx,
          z: sz,
          groundY: 0,
          airborneY: 0,
          airborneVel: 0,
          facing: team === 0 ? Math.PI * 0.5 : -Math.PI * 0.5,
          radius: 0.72,

          alive: true,
          level: 1,
          xp: 0,
          xpNext: 120,
          gold: 300,
          kills: 0,
          deaths: 0,
          assists: 0,
          multiKillCount: 0,
          multiKillWindow: 0,

          maxHp: cls.maxHp,
          hp: cls.maxHp,
          shield: 0,
          shieldTimer: 0,
          maxMp: 600,
          mp: 600,
          atk: cls.atk,
          armor: cls.armor,
          critRate: cls.critRate,
          baseMoveSpeed: cls.moveSpeed,
          attackRange: cls.attackRange,
          attackCue: cls.attackCue,

          moveInputX: 0,
          moveInputZ: 0,
          moveSpeedCur: 0,
          attackCombo: 0,

          cdAtk: 0,
          cdS1: 0,
          cdS2: 0,
          cdS3: isPlayer ? 0 : (4.0 + (slot % 5) * 2.4),
          cdFlash: 0,
          cdHeal: 0,
          cdRecall: 0,

          stunTimer: 0,
          slowTimer: 0,
          slowPct: 0,
          speedBoostTimer: 0,
          dashTimer: 0,
          dashVx: 0,
          dashVz: 0,
          dashGhostTick: 0,
          recallChannel: 0,
          hitFlash: 0,

          inBush: -1,
          revealTimer: 0,
          revealedToEnemy: false,
          lastDamagedByHero: null,

          aiState: "PushLane",
          aiThinkTimer: slot * 0.08,
          aiSkillLock: 0,
          laneOffsetZ: lateral * 0.75,
          strafeSign: slot % 2 === 0 ? 1 : -1,
          respawnTimer: 0,
          respawnMax: 6.0
        };

        this.heroes.push(hero);
        if (isPlayer) this.player = hero;
      }
    }

    // Spawn opening minion wave immediately
    this.spawnMinionWave();
  }

  toggleStressMode() {
    const nextSize = this.teamSize === 5 ? 10 : 5;
    const clsId = CLASS_ORDER[this.playerClassIdx];
    this.initMatch(nextSize, clsId);
    if (this.hud) {
      this.hud.pushBanner(nextSize === 10 ? "10v10 极限团战压测开启！" : "5v5 王者峡谷标准团战", "#38e8ff", 1.8);
    }
    return nextSize;
  }

  cyclePlayerClass() {
    this.playerClassIdx = (this.playerClassIdx + 1) % CLASS_ORDER.length;
    const nextId = CLASS_ORDER[this.playerClassIdx];
    const cls = HERO_CLASSES[nextId];
    const p = this.player;
    if (!p) return nextId;

    p.classId = nextId;
    p.name = cls.title;
    p.rig.rebuildClass(nextId);

    const hpRatio = p.alive ? p.hp / p.maxHp : 1;
    const lvBonus = p.level - 1;
    p.maxHp = cls.maxHp + lvBonus * 235;
    p.hp = Math.max(1, Math.round(p.maxHp * hpRatio));
    p.atk = cls.atk + lvBonus * 18;
    p.armor = cls.armor + lvBonus * 9;
    p.critRate = cls.critRate;
    p.baseMoveSpeed = cls.moveSpeed;
    p.attackRange = cls.attackRange;
    p.attackCue = cls.attackCue;
    p.cdS1 = 0;
    p.cdS2 = 0;
    p.cdS3 = 0;

    this.vfx.spawnLightPillar(p.x, p.z, 1.0, 9, 0x38e8ff, 0.42);
    this.sfx.play("level_up");
    if (this.hud) {
      this.hud.pushBanner("切换英雄 · " + cls.title + " (" + cls.role + ")", "#f5d487", 1.5);
    }
    return nextId;
  }

  spawnMinionWave() {
    this.waveCount++;
    // 3 Melee Infantry + 1 Ranged Caster per team every 12s (§2.4)
    for (let team = 0; team <= 1; team++) {
      const teamDir = team === 0 ? 1 : -1;
      const baseX = team === 0 ? -41.5 : 41.5;
      for (let k = 0; k < 4; k++) {
        const isCaster = k === 3;
        const m = this._allocMinion();
        if (!m) break;
        const backOffset = isCaster ? -2.4 : -(k * 1.15);
        const slotZ = isCaster ? 0 : (k - 1) * 1.25;
        const mx = baseX + teamDir * backOffset;
        const mz = laneCenterZ(mx) + slotZ;
        const waveScale = 1 + Math.min(8, this.waveCount - 1) * 0.06;

        m.id = this._nextMinionId++;
        m.active = true;
        m.alive = true;
        m.isCaster = isCaster;
        m.team = team;
        m.x = mx;
        m.z = mz;
        m.groundY = 0;
        m.airborneY = 0;
        m.airborneVel = 0;
        m.airborneTimer = 0;
        m.facing = team === 0 ? Math.PI * 0.5 : -Math.PI * 0.5;
        m.radius = isCaster ? 0.44 : 0.50;
        m.moveSpeed = 4.15;
        m.attackRange = isCaster ? 6.4 : 1.45;
        m.maxHp = Math.round((isCaster ? 460 : 720) * waveScale);
        m.hp = m.maxHp;
        m.atk = Math.round((isCaster ? 68 : 46) * waveScale);
        m.armor = isCaster ? 12 : 26;
        m.cdAtk = 0;
        m.attackAnim = 0;
        m.moving = true;
        m.laneSlotZ = slotZ;
      }
    }
  }

  _allocMinion() {
    for (let i = 0; i < this.minions.length; i++) {
      if (!this.minions[i].alive) return this.minions[i];
    }
    return null;
  }

  _allocProjectile() {
    for (let i = 0; i < this.projectiles.length; i++) {
      if (!this.projectiles[i].active) return this.projectiles[i];
    }
    return null;
  }

  _allocDelayedStrike() {
    for (let i = 0; i < this.delayedStrikes.length; i++) {
      if (!this.delayedStrikes[i].active) return this.delayedStrikes[i];
    }
    return null;
  }

  // --- Visibility & Stealth Bush Helpers ---
  isUnitVisibleToTeam(unit, viewerTeam) {
    if (!unit.alive) return false;
    if (unit.team === viewerTeam) return true;
    if (!unit.isHero) return true;
    if (unit.inBush < 0) return true;
    return unit.revealedToEnemy;
  }

  /**
   * Smart Target Priority (§3.2):
   * Lowest-HP visible enemy hero in range > Nearest visible enemy hero > Enemy minion > Enemy tower/crystal.
   */
  findPlayerSmartTarget(maxSearchRange) {
    const p = this.player;
    if (!p || !p.alive) return null;
    const range = maxSearchRange || Math.max(4.6, p.attackRange + 1.8);

    let bestHero = null;
    let bestHeroScore = 1e9;
    for (let i = 0; i < this.heroes.length; i++) {
      const h = this.heroes[i];
      if (!h.alive || h.team === p.team || !this.isUnitVisibleToTeam(h, p.team)) continue;
      const d = Math.hypot(h.x - p.x, h.z - p.z);
      if (d <= range) {
        const score = (h.hp / h.maxHp) * 10 + d * 0.35;
        if (score < bestHeroScore) {
          bestHeroScore = score;
          bestHero = h;
        }
      }
    }
    if (bestHero) return bestHero;

    let bestMinion = null;
    let bestMinionD = range;
    for (let i = 0; i < this.minions.length; i++) {
      const m = this.minions[i];
      if (!m.alive || m.team === p.team) continue;
      const d = Math.hypot(m.x - p.x, m.z - p.z);
      if (d <= bestMinionD) {
        bestMinionD = d;
        bestMinion = m;
      }
    }
    if (bestMinion) return bestMinion;

    let bestStruct = null;
    let bestStructD = range + 1.8;
    for (let i = 0; i < this.structures.length; i++) {
      const st = this.structures[i];
      if (!st.alive || st.team === p.team || !this.isStructureVulnerable(st)) continue;
      const d = Math.hypot(st.x - p.x, st.z - p.z);
      if (d <= bestStructD) {
        bestStructD = d;
        bestStruct = st;
      }
    }
    return bestStruct;
  }

  isStructureVulnerable(st) {
    if (st.kind === "tower") return true;
    // Base crystal becomes vulnerable once that team's outer tower falls (or if damaged)
    for (let i = 0; i < this.structures.length; i++) {
      const other = this.structures[i];
      if (other.team === st.team && other.kind === "tower" && other.alive) {
        return false;
      }
    }
    return true;
  }

  findBestVisibleEnemyHero(seeker, radius) {
    let best = null;
    let bestScore = 1e9;
    for (let i = 0; i < this.heroes.length; i++) {
      const h = this.heroes[i];
      if (!h.alive || h.team === seeker.team || !this.isUnitVisibleToTeam(h, seeker.team)) continue;
      const d = Math.hypot(h.x - seeker.x, h.z - seeker.z);
      if (d <= radius) {
        const score = (h.hp / h.maxHp) * 8 + d * 0.45;
        if (score < bestScore) {
          bestScore = score;
          best = h;
        }
      }
    }
    return best;
  }

  countEnemyHeroesNear(myTeam, x, z, radius) {
    let c = 0;
    const r2 = radius * radius;
    for (let i = 0; i < this.heroes.length; i++) {
      const h = this.heroes[i];
      if (!h.alive || h.team === myTeam) continue;
      const dx = h.x - x;
      const dz = h.z - z;
      if (dx * dx + dz * dz <= r2) c++;
    }
    return c;
  }

  findNearestLaneTarget(seeker, radius) {
    let best = null;
    let bestD = radius;
    for (let i = 0; i < this.minions.length; i++) {
      const m = this.minions[i];
      if (!m.alive || m.team === seeker.team) continue;
      const d = Math.hypot(m.x - seeker.x, m.z - seeker.z);
      if (d < bestD) {
        bestD = d;
        best = m;
      }
    }
    if (best) return best;

    for (let i = 0; i < this.structures.length; i++) {
      const st = this.structures[i];
      if (!st.alive || st.team === seeker.team || !this.isStructureVulnerable(st)) continue;
      const d = Math.hypot(st.x - seeker.x, st.z - seeker.z);
      if (d < bestD + 2.5) {
        bestD = d;
        best = st;
      }
    }
    return best;
  }

  findMinionTarget(minion, radius) {
    let bestM = null;
    let bestMD = radius;
    for (let i = 0; i < this.minions.length; i++) {
      const m = this.minions[i];
      if (!m.alive || m.team === minion.team) continue;
      const d = Math.hypot(m.x - minion.x, m.z - minion.z);
      if (d < bestMD) {
        bestMD = d;
        bestM = m;
      }
    }
    if (bestM) return bestM;

    for (let i = 0; i < this.structures.length; i++) {
      const st = this.structures[i];
      if (!st.alive || st.team === minion.team || !this.isStructureVulnerable(st)) continue;
      const d = Math.hypot(st.x - minion.x, st.z - minion.z);
      if (d < radius + 1.5) return st;
    }

    let bestH = null;
    let bestHD = radius * 0.85;
    for (let i = 0; i < this.heroes.length; i++) {
      const h = this.heroes[i];
      if (!h.alive || h.team === minion.team || !this.isUnitVisibleToTeam(h, minion.team)) continue;
      const d = Math.hypot(h.x - minion.x, h.z - minion.z);
      if (d < bestHD) {
        bestHD = d;
        bestH = h;
      }
    }
    return bestH;
  }

  // --- Combat Actions (Basic Attack, Skill 1/2/3, Flash, Heal, Recall) ---
  _soundAtten(x, z) {
    if (!this.player) return 0.6;
    const d = Math.hypot(x - this.player.x, z - this.player.z);
    if (d < 6) return 1.0;
    if (d > 26) return 0.0;
    return 1.0 - (d - 6) / 24;
  }

  performBasicAttack(hero, explicitTarget) {
    if (!hero.alive || hero.cdAtk > 0 || hero.stunTimer > 0 || this.matchResult) return false;

    let target = explicitTarget;
    if (!target || !target.alive) {
      target = hero.isPlayer
        ? this.findPlayerSmartTarget(hero.attackRange + 2.8)
        : (this.findBestVisibleEnemyHero(hero, hero.attackRange + 1.2) || this.findNearestLaneTarget(hero, hero.attackRange + 1.5));
    }

    const isRanged = hero.classId === "mage" || hero.classId === "marksman";

    if (target && target.alive) {
      const dx = target.x - hero.x;
      const dz = target.z - hero.z;
      const dist = Math.hypot(dx, dz) || 0.01;
      const reach = hero.attackRange + (target.radius || 0.6);

      // If player tapped basic attack slightly out of melee reach, lunge/step slightly toward target
      if (dist > reach) {
        if (hero.isPlayer && dist <= reach + 2.6) {
          hero.facing = Math.atan2(dx, dz);
          const step = Math.min(1.35, dist - reach + 0.25);
          hero.x += (dx / dist) * step;
          hero.z += (dz / dist) * step;
        } else if (!hero.isPlayer) {
          return false;
        }
      }
      hero.facing = Math.atan2(dx, dz);
    }

    hero.recallChannel = 0;
    hero.revealTimer = 1.15;
    hero.cdAtk = hero.classId === "marksman" ? 0.52 : (hero.classId === "assassin" ? 0.58 : 0.68);
    hero.attackCombo = (hero.attackCombo + 1) % 2;
    hero.rig.playState(hero.attackCombo === 0 ? "Attack1" : "Attack2", 0.38, 1.15);

    const atten = this._soundAtten(hero.x, hero.z);
    if (atten > 0.2) this.sfx.play(hero.attackCue, atten);

    const fxDirX = Math.sin(hero.facing);
    const fxDirZ = Math.cos(hero.facing);

    if (isRanged) {
      const pr = this._allocProjectile();
      if (pr) {
        pr.active = true;
        pr.kind = hero.classId === "mage" ? "orb" : "bolt";
        pr.team = hero.team;
        pr.owner = hero;
        pr.homingTarget = target && target.alive ? target : null;
        pr.x = hero.x + fxDirX * 0.8;
        pr.y = 1.35;
        pr.z = hero.z + fxDirZ * 0.8;
        pr.speed = hero.classId === "marksman" ? 24.0 : 19.5;
        pr.vx = fxDirX * pr.speed;
        pr.vz = fxDirZ * pr.speed;
        pr.radius = 0.45;
        pr.dmg = hero.atk;
        pr.pierce = false;
        pr.hitMask = 0;
        pr.age = 0;
        pr.maxAge = 0.62;
        pr.roll = 0;
        pr.color = hero.classId === "mage" ? 0x38e8ff : 0xfb923c;
      }
    } else {
      // Melee 3D crescent blade slash + frontal cleave hit check
      const slashCol = hero.team === 0 ? 0x38e8ff : 0xff5a5f;
      this.vfx.spawnSlash(
        hero.x + fxDirX * 0.9,
        1.15,
        hero.z + fxDirZ * 0.9,
        hero.facing,
        1.85,
        slashCol,
        0.22,
        hero.attackCombo === 0 ? 4.5 : -4.5,
        hero.attackCombo === 0 ? 0.22 : -0.22
      );

      if (target && target.alive && Math.hypot(target.x - hero.x, target.z - hero.z) <= hero.attackRange + (target.radius || 0.6) + 0.6) {
        this.applyDamage(hero, target, hero.atk, true);
      } else {
        // Frontal cleave fallback when swinging freely
        this._damageFrontalCone(hero, hero.attackRange + 0.7, 1.35, hero.atk, true);
      }
    }
    return true;
  }

  performMinionAttack(minion, target) {
    if (!target || !target.alive) return;
    if (!minion.isCaster) {
      this.applyDamage(minion, target, minion.atk, false);
    } else {
      const pr = this._allocProjectile();
      if (!pr) return;
      const dx = target.x - minion.x;
      const dz = target.z - minion.z;
      const dl = Math.hypot(dx, dz) || 1;
      pr.active = true;
      pr.kind = "orb";
      pr.team = minion.team;
      pr.owner = minion;
      pr.homingTarget = target;
      pr.x = minion.x;
      pr.y = 1.1;
      pr.z = minion.z;
      pr.speed = 15.5;
      pr.vx = (dx / dl) * pr.speed;
      pr.vz = (dz / dl) * pr.speed;
      pr.radius = 0.35;
      pr.dmg = minion.atk;
      pr.pierce = false;
      pr.hitMask = 0;
      pr.age = 0;
      pr.maxAge = 0.75;
      pr.roll = 0;
      pr.color = minion.team === 0 ? 0x60a5fa : 0xf87171;
    }
  }

  castSkill(hero, slotKey, dirX, dirZ, aimDist) {
    if (!hero.alive || hero.stunTimer > 0 || this.matchResult) return false;
    const spec = getSkillSpec(hero.classId, slotKey);
    if (!spec) return false;

    if (slotKey === "s1" && hero.cdS1 > 0) return false;
    if (slotKey === "s2" && hero.cdS2 > 0) return false;
    if (slotKey === "s3" && hero.cdS3 > 0) return false;

    // Normalize aim vector; auto-aim toward nearest enemy hero if vector is zero (short tap §3.2!)
    let nx = dirX;
    let nz = dirZ;
    let len = Math.hypot(nx, nz);
    let targetDist = aimDist;
    if (len < 0.05) {
      const autoT = this.findBestVisibleEnemyHero(hero, spec.maxRange + 1.5) || this.findNearestLaneTarget(hero, spec.maxRange);
      if (autoT) {
        const dx = autoT.x - hero.x;
        const dz = autoT.z - hero.z;
        const dl = Math.hypot(dx, dz) || 1;
        nx = dx / dl;
        nz = dz / dl;
        targetDist = Math.min(spec.maxRange, dl);
      } else {
        nx = Math.sin(hero.facing);
        nz = Math.cos(hero.facing);
        targetDist = spec.maxRange * 0.75;
      }
    } else {
      nx /= len;
      nz /= len;
      if (targetDist === undefined || targetDist <= 0) targetDist = spec.maxRange * 0.85;
    }
    targetDist = Math.min(spec.maxRange, Math.max(0.5, targetDist));

    hero.facing = Math.atan2(nx, nz);
    hero.recallChannel = 0;
    hero.revealTimer = 1.3;
    const lvScale = 1 + (hero.level - 1) * 0.075;
    const totalDmg = Math.round(spec.baseDmg * lvScale + hero.atk * spec.atkRatio);
    const atten = this._soundAtten(hero.x, hero.z);

    if (slotKey === "s1") {
      hero.cdS1 = spec.cd;
      hero.rig.playState("Skill1", 0.45, 1.05);
      if (atten > 0.2) this.sfx.play("skill1", atten);

      this.vfx.spawnSlash(hero.x + nx * 1.1, 1.2, hero.z + nz * 1.1, hero.facing, 2.2, spec.color, 0.26, 0, 0);

      const pr = this._allocProjectile();
      if (pr) {
        pr.active = true;
        pr.kind = "wave";
        pr.team = hero.team;
        pr.owner = hero;
        pr.homingTarget = null;
        pr.x = hero.x + nx * 1.0;
        pr.y = 1.15;
        pr.z = hero.z + nz * 1.0;
        pr.speed = spec.projSpeed;
        pr.vx = nx * pr.speed;
        pr.vz = nz * pr.speed;
        pr.radius = spec.width * 0.85;
        pr.dmg = totalDmg;
        pr.pierce = spec.pierce;
        pr.hitMask = 0;
        pr.age = 0;
        pr.maxAge = spec.maxRange / pr.speed;
        pr.roll = 0;
        pr.color = spec.color;
      }
      return true;
    }

    if (slotKey === "s2") {
      hero.cdS2 = spec.cd;
      hero.rig.playState("Skill2", 0.44, 1.1);
      if (atten > 0.2) this.sfx.play("skill2_dash", atten);

      // Grant tactical shield
      if (spec.shield > 0) {
        hero.shield = Math.round(spec.shield * lvScale);
        hero.shieldTimer = 3.2;
      }

      // Start high-speed dash + spawn 3D translucent afterimages along path (§3.2)
      const dashDur = 0.20;
      const actualDist = Math.max(2.0, targetDist);
      hero.dashTimer = dashDur;
      hero.dashVx = (nx * actualDist) / dashDur;
      hero.dashVz = (nz * actualDist) / dashDur;
      hero.dashGhostTick = 0;
      this.vfx.spawnDashGhost(hero.x, hero.groundY, hero.z, hero.facing, 1.05, spec.color);

      // Schedule ring slash + AoE damage + slow right as dash lands!
      const ds = this._allocDelayedStrike();
      if (ds) {
        ds.active = true;
        ds.timer = dashDur;
        ds.team = hero.team;
        ds.caster = hero;
        ds.x = hero.x + nx * actualDist;
        ds.z = hero.z + nz * actualDist;
        ds.radius = spec.aoeRadius;
        ds.dmg = totalDmg;
        ds.knockupDur = 0;
        ds.slowPct = spec.slowPct;
        ds.slowDur = spec.slowDur;
        ds.followCaster = true;
        ds.shake = hero.isPlayer ? 0.24 : 0;
        ds.color = spec.color;
      }
      return true;
    }

    if (slotKey === "s3") {
      hero.cdS3 = spec.cd;
      hero.rig.playState("Ult", 0.70, 1.0);
      if (atten > 0.15) this.sfx.play("ult_starfall", atten);

      const landX = Math.max(-56, Math.min(56, hero.x + nx * targetDist));
      const landZ = Math.max(-30, Math.min(30, hero.z + nz * targetDist));

      if (spec.leapToTarget) {
        const leapDur = 0.32;
        hero.dashTimer = leapDur;
        hero.dashVx = (landX - hero.x) / leapDur;
        hero.dashVz = (landZ - hero.z) / leapDur;
        hero.dashGhostTick = 0.04;
      }

      // Unfold giant rotating Bagua magic array + 5 cascading celestial starfall pillars (§3.2!)
      this.vfx.spawnBaguaCircle(landX, landZ, spec.aoeRadius * 1.06, spec.color, 1.35, 2.8);
      this.vfx.spawnLightPillar(landX, landZ, 1.25, 15, spec.color, 0.58, 0.22);
      for (let k = 0; k < 4; k++) {
        const ang = (k * Math.PI) / 2 + 0.4;
        const px = landX + Math.cos(ang) * (spec.aoeRadius * 0.58);
        const pz = landZ + Math.sin(ang) * (spec.aoeRadius * 0.58);
        this.vfx.spawnLightPillar(px, pz, 0.72, 12.5, 0x38e8ff, 0.48, 0.12 + k * 0.06);
      }

      const ds = this._allocDelayedStrike();
      if (ds) {
        ds.active = true;
        ds.timer = 0.30;
        ds.team = hero.team;
        ds.caster = hero;
        ds.x = landX;
        ds.z = landZ;
        ds.radius = spec.aoeRadius;
        ds.dmg = totalDmg;
        ds.knockupDur = spec.knockupDur;
        ds.slowPct = 0.30;
        ds.slowDur = 1.5;
        ds.followCaster = false;
        ds.shake = hero.isPlayer ? 0.62 : (this._soundAtten(landX, landZ) > 0.6 ? 0.28 : 0);
        ds.color = spec.color;
      }
      return true;
    }

    return false;
  }

  castFlash(hero, dirX, dirZ) {
    if (!hero || !hero.alive || hero.cdFlash > 0 || hero.stunTimer > 0 || this.matchResult) return false;
    hero.cdFlash = SUMMONER_SPELLS.flash.cd;
    hero.recallChannel = 0;

    let nx = dirX;
    let nz = dirZ;
    const len = Math.hypot(nx, nz);
    if (len > 0.1) {
      nx /= len;
      nz /= len;
    } else {
      nx = Math.sin(hero.facing);
      nz = Math.cos(hero.facing);
    }

    this.vfx.spawnLightPillar(hero.x, hero.z, 0.7, 7, 0xfacc15, 0.32, 0);
    this.vfx.spawnBurst(hero.x, 1.0, hero.z, 10, 0xfacc15, 5.5, 1.0);

    hero.x = Math.max(-56, Math.min(56, hero.x + nx * SUMMONER_SPELLS.flash.dist));
    hero.z = Math.max(-30, Math.min(30, hero.z + nz * SUMMONER_SPELLS.flash.dist));
    hero.facing = Math.atan2(nx, nz);
    this._clampToPlayableBounds(hero);

    this.vfx.spawnLightPillar(hero.x, hero.z, 0.85, 8.5, 0xfef08a, 0.38, 0);
    this.vfx.spawnBurst(hero.x, 1.0, hero.z, 12, 0xfef08a, 6.2, 1.1);
    this.sfx.play("flash", this._soundAtten(hero.x, hero.z));
    return true;
  }

  castHeal(hero) {
    if (!hero || !hero.alive || hero.cdHeal > 0 || this.matchResult) return false;
    hero.cdHeal = SUMMONER_SPELLS.heal.cd;
    const amount = SUMMONER_SPELLS.heal.healBase + hero.level * SUMMONER_SPELLS.heal.healLevel;

    // Heal self + nearby lowest allied hero within 7 units
    for (let i = 0; i < this.heroes.length; i++) {
      const ally = this.heroes[i];
      if (!ally.alive || ally.team !== hero.team) continue;
      if (Math.hypot(ally.x - hero.x, ally.z - hero.z) <= 7.0) {
        const gain = ally === hero ? amount : Math.round(amount * 0.65);
        ally.hp = Math.min(ally.maxHp, ally.hp + gain);
        ally.speedBoostTimer = SUMMONER_SPELLS.heal.speedBoostDur;
        if (this.hud && (ally === this.player || hero === this.player)) {
          this.hud.spawnFloatingText(ally.x, 2.2, ally.z, "+" + gain, "#4ade80", false);
        }
      }
    }
    this.vfx.spawnBaguaCircle(hero.x, hero.z, 3.2, 0x4ade80, 0.75, 2.0);
    this.vfx.spawnBurst(hero.x, 1.0, hero.z, 10, 0x4ade80, 4.5, 0.9);
    this.sfx.play("heal", this._soundAtten(hero.x, hero.z));
    return true;
  }

  startRecall(hero) {
    if (!hero || !hero.alive || hero.cdRecall > 0 || hero.recallChannel > 0 || this.matchResult) return false;
    hero.cdRecall = SUMMONER_SPELLS.recall.cd;
    hero.recallChannel = SUMMONER_SPELLS.recall.channelDur;
    this.vfx.spawnBaguaCircle(hero.x, hero.z, 2.1, 0x38bdf8, SUMMONER_SPELLS.recall.channelDur, 3.2);
    this.vfx.spawnLightPillar(hero.x, hero.z, 0.85, 11, 0x38bdf8, SUMMONER_SPELLS.recall.channelDur, 0);
    this.sfx.play("recall", 1.0);
    return true;
  }

  // --- Damage, Armor Mitigation, Crit, Tower Aggro Transfer & Kill Rewards ---
  applyDamage(attacker, victim, rawDmg, canCrit = false, forceCrit = false) {
    if (!victim || !victim.alive || this.matchResult) return 0;

    let isCrit = forceCrit;
    if (!isCrit && canCrit && attacker && attacker.critRate) {
      // Deterministic-friendly pseudo-random crit
      isCrit = Math.random() < attacker.critRate;
    }

    const critMult = isCrit ? 1.75 : 1.0;
    const armor = victim.armor || (victim.isStructure ? 110 : 20);
    const mitigation = 100 / (100 + Math.max(0, armor));
    let finalDmg = Math.max(12, Math.round(rawDmg * critMult * mitigation));

    // Structure protection if outer tower is still standing
    if (victim.isStructure && !this.isStructureVulnerable(victim)) {
      return 0;
    }

    // Break victim's recall channel
    if (victim.isHero) {
      victim.recallChannel = 0;
      victim.hitFlash = 0.11;
      if (attacker && attacker.isHero) {
        victim.lastDamagedByHero = attacker;
        // HONOR OF KINGS TOWER AGGRO RULE (§3.3):
        // Attacking an enemy hero under their tower immediately transfers tower aggro onto the attacker!
        this._checkTowerAggroTransfer(attacker, victim);
      }
    }

    // Absorb with tactical shield first
    if (victim.shield && victim.shield > 0) {
      if (victim.shield >= finalDmg) {
        victim.shield -= finalDmg;
        finalDmg = 0;
      } else {
        finalDmg -= victim.shield;
        victim.shield = 0;
      }
    }

    victim.hp = Math.max(0, victim.hp - finalDmg);

    // Floating damage numbers & hit sparks near player or camera view
    const nearPlayer = this.player && Math.hypot(victim.x - this.player.x, victim.z - this.player.z) < 22;
    if (nearPlayer && finalDmg > 0) {
      this.vfx.spawnBurst(
        victim.x,
        1.15 + (victim.airborneY || 0),
        victim.z,
        isCrit ? 9 : 4,
        isCrit ? 0xfacc15 : (attacker && attacker.team === 0 ? 0x38e8ff : 0xff5a5f),
        isCrit ? 6.4 : 4.2,
        isCrit ? 1.15 : 0.8
      );

      if (this.hud && (attacker === this.player || victim === this.player)) {
        const qDmg = Math.max(10, Math.round(finalDmg / 5) * 5);
        const txt = isCrit ? "暴击" + qDmg : String(qDmg);
        const col = victim === this.player ? "#ff4d4f" : (isCrit ? "#facc15" : "#f8fafc");
        this.hud.spawnFloatingText(victim.x, 2.0 + (victim.airborneY || 0), victim.z, txt, col, isCrit);
      }
      if (isCrit && attacker === this.player) {
        this.sfx.play("hit_crit", 1.0);
      } else if (attacker === this.player || victim === this.player) {
        this.sfx.play("hit_soft", 0.85);
      }
    }

    if (victim.hp <= 0) {
      this._handleUnitDeath(attacker, victim);
    }
    return finalDmg;
  }

  _checkTowerAggroTransfer(attackerHero, victimHero) {
    for (let i = 0; i < this.structures.length; i++) {
      const st = this.structures[i];
      if (!st.alive || st.team !== victimHero.team) continue;
      const distAttacker = Math.hypot(attackerHero.x - st.x, attackerHero.z - st.z);
      if (distAttacker <= st.range) {
        const wasLocked = st.lockedTarget === attackerHero;
        st.lockedTarget = attackerHero;
        st.aggroLockTimer = 3.2;
        if (!wasLocked && attackerHero.isPlayer) {
          this.sfx.play("tower_warn", 1.0);
          if (this.hud) {
            this.hud.pushBanner("防御塔已锁定你！迅速撤离！", "#ff4d4f", 1.3);
          }
        }
      }
    }
  }

  _handleUnitDeath(killer, victim) {
    victim.alive = false;

    if (victim.isMinion) {
      this.vfx.spawnBurst(victim.x, 0.8, victim.z, 7, victim.team === 0 ? 0x38bdf8 : 0xf87171, 4.5, 0.85);
      // Grant XP & Gold to nearby enemy heroes (and extra last-hit gold to killer)
      for (let i = 0; i < this.heroes.length; i++) {
        const h = this.heroes[i];
        if (!h.alive || h.team === victim.team) continue;
        if (Math.hypot(h.x - victim.x, h.z - victim.z) <= 13.5) {
          const goldGain = killer === h ? 48 : 26;
          h.gold += goldGain;
          this._grantHeroXp(h, 46);
          if (killer === h && h.isPlayer && this.hud) {
            this.hud.spawnFloatingText(victim.x, 1.6, victim.z, "+" + goldGain + "G", "#fbbf24", false);
          }
        }
      }
      return;
    }

    if (victim.isStructure) {
      this.vfx.spawnBaguaCircle(victim.x, victim.z, 4.8, 0xf59e0b, 1.4, 1.8);
      this.vfx.spawnLightPillar(victim.x, victim.z, 1.6, 16, 0xfacc15, 0.9, 0);
      this.vfx.spawnBurst(victim.x, 2.0, victim.z, 26, 0xfacc15, 8.5, 1.4);

      if (victim.kind === "crystal") {
        // Match Victory / Defeat!
        const playerWon = victim.team !== (this.player ? this.player.team : 0);
        this.matchResult = playerWon ? "victory" : "defeat";
        this.sfx.play(playerWon ? "victory" : "defeat", 1.0);
        if (this.hud) {
          this.hud.pushBanner(playerWon ? "胜利 VICTORY · 敌方水晶已摧毁！" : "失败 DEFEAT · 己方水晶陷落", playerWon ? "#f5d487" : "#ff4d4f", 6.0);
        }
      } else {
        this.sfx.play("kill_fanfare", 1.0);
        if (this.hud) {
          const msg = victim.team === 0 ? "己方外塔被摧毁！" : "摧毁敌方中路外塔！全队 +150G";
          this.hud.pushBanner(msg, victim.team === 0 ? "#ff6b6b" : "#f5d487", 2.4);
        }
        for (let i = 0; i < this.heroes.length; i++) {
          const h = this.heroes[i];
          if (h.team !== victim.team) {
            h.gold += 150;
            this._grantHeroXp(h, 110);
          }
        }
      }
      return;
    }

    if (victim.isHero) {
      victim.deaths++;
      victim.respawnMax = Math.min(14, 5.0 + victim.level * 0.55);
      victim.respawnTimer = victim.respawnMax;
      victim.shield = 0;
      victim.dashTimer = 0;
      victim.airborneY = 0;
      victim.stunTimer = 0;

      this.vfx.spawnBurst(victim.x, 1.2, victim.z, 16, victim.team === 0 ? 0x38bdf8 : 0xf43f5e, 6.8, 1.2);

      // Credit killer hero (or last hero who damaged victim within timeout)
      const heroKiller = (killer && killer.isHero) ? killer : victim.lastDamagedByHero;
      if (victim.team === 1) this.blueKills++;
      else this.redKills++;

      // Assist & nearby XP/Gold rewards
      for (let i = 0; i < this.heroes.length; i++) {
        const h = this.heroes[i];
        if (h.team === victim.team || !h.alive) continue;
        if (h === heroKiller) continue;
        if (Math.hypot(h.x - victim.x, h.z - victim.z) <= 15.0) {
          h.assists++;
          h.gold += 95;
          this._grantHeroXp(h, 90);
        }
      }

      if (heroKiller) {
        heroKiller.kills++;
        heroKiller.gold += 220;
        this._grantHeroXp(heroKiller, 165);

        if (heroKiller.multiKillWindow > 0) {
          heroKiller.multiKillCount = Math.min(5, heroKiller.multiKillCount + 1);
        } else {
          heroKiller.multiKillCount = 1;
        }
        heroKiller.multiKillWindow = 8.5;

        let title = MULTIKILL_TITLES[heroKiller.multiKillCount] || MULTIKILL_TITLES[5];
        if (!this.firstBloodTaken) {
          this.firstBloodTaken = true;
          title = "第一滴血 FIRST BLOOD!";
        }

        this.sfx.play("kill_fanfare", 1.0);
        if (this.hud) {
          const col = heroKiller.team === 0 ? "#f5d487" : "#ff6b6b";
          this.hud.pushKillFeed(heroKiller.name, victim.name, heroKiller.team === 0);
          if (heroKiller.isPlayer || victim.isPlayer || heroKiller.multiKillCount >= 2 || title.indexOf("第一滴血") >= 0) {
            this.hud.pushBanner(heroKiller.name + " · " + title, col, 2.2);
          }
        }
      }

      // Check Team Wipe (团灭 ACED!)
      let anyAlive = false;
      for (let i = 0; i < this.heroes.length; i++) {
        if (this.heroes[i].team === victim.team && this.heroes[i].alive) {
          anyAlive = true;
          break;
        }
      }
      if (!anyAlive && this.hud) {
        this.hud.pushBanner("团灭 ACED!", victim.team === 1 ? "#38e8ff" : "#ff4d4f", 2.5);
      }
    }
  }

  _grantHeroXp(hero, amount) {
    if (hero.level >= 15) return;
    hero.xp += amount;
    while (hero.level < 15 && hero.xp >= hero.xpNext) {
      hero.xp -= hero.xpNext;
      hero.level++;
      hero.xpNext = Math.round(120 + (hero.level - 1) * 65);

      // Upgrade attributes automatically (1..15 growth §3.3)
      hero.maxHp += 235;
      hero.hp = Math.min(hero.maxHp, hero.hp + 310);
      hero.atk += 18;
      hero.armor += 9;

      if (hero.isPlayer) {
        this.vfx.spawnLightPillar(hero.x, hero.z, 0.95, 10, 0xf5d487, 0.55, 0);
        this.vfx.spawnBaguaCircle(hero.x, hero.z, 2.4, 0xf5d487, 0.65, 3.0);
        this.sfx.play("level_up", 1.0);
        if (this.hud) {
          this.hud.spawnFloatingText(hero.x, 2.5, hero.z, "LV." + hero.level + " 升级!", "#f5d487", true);
        }
      }
    }
  }

  _damageFrontalCone(attacker, range, halfAngleRad, dmg, canCrit) {
    const fx = Math.sin(attacker.facing);
    const fz = Math.cos(attacker.facing);
    const cosThresh = Math.cos(halfAngleRad);

    for (let i = 0; i < this.heroes.length; i++) {
      const h = this.heroes[i];
      if (!h.alive || h.team === attacker.team) continue;
      const dx = h.x - attacker.x;
      const dz = h.z - attacker.z;
      const d = Math.hypot(dx, dz);
      if (d <= range + h.radius && (d < 0.5 || (dx * fx + dz * fz) / d >= cosThresh)) {
        this.applyDamage(attacker, h, dmg, canCrit);
      }
    }
    for (let i = 0; i < this.minions.length; i++) {
      const m = this.minions[i];
      if (!m.alive || m.team === attacker.team) continue;
      const dx = m.x - attacker.x;
      const dz = m.z - attacker.z;
      const d = Math.hypot(dx, dz);
      if (d <= range + m.radius && (d < 0.5 || (dx * fx + dz * fz) / d >= cosThresh)) {
        this.applyDamage(attacker, m, dmg, false);
      }
    }
  }

  // --- Fixed 60Hz Simulation Step (`step(dt)` where dt = 1/60) ---
  step(dt, renderer) {
    if (this.matchResult) return;

    this.matchTime += dt;
    this.waveTimer -= dt;
    if (this.waveTimer <= 0) {
      this.waveTimer = 12.0; // Every 12s spawn 3 melee + 1 mage minion (§2.4)
      this.spawnMinionWave();
    }

    // 1. Reset bush occupancy flags
    for (let b = 0; b < this.arena.bushes.length; b++) {
      this.arena.bushes[b].allyOccupied = 0;
    }

    // 2. Update Hero Timers, Respawn, Stealth Bush State, AI & Movement
    const playerTeam = this.player ? this.player.team : 0;
    for (let i = 0; i < this.heroes.length; i++) {
      const h = this.heroes[i];
      if (!h.alive) {
        h.respawnTimer -= dt;
        if (h.respawnTimer <= 0) {
          const f = FOUNTAIN_DEFS[h.team];
          h.alive = true;
          h.hp = h.maxHp;
          h.mp = h.maxMp;
          h.x = f.x + (h.team === 0 ? 2.2 : -2.2);
          h.z = f.z + ((h.slot % 5) - 2) * 1.1;
          h.airborneY = 0;
          h.stunTimer = 0;
          h.lastDamagedByHero = null;
          h.rig.playState("Idle", 0, 1.0);
          this.vfx.spawnLightPillar(h.x, h.z, 0.85, 9, h.team === 0 ? 0x38e8ff : 0xf43f5e, 0.45, 0);
        }
        continue;
      }

      if (h.cdAtk > 0) h.cdAtk = Math.max(0, h.cdAtk - dt);
      if (h.cdS1 > 0) h.cdS1 = Math.max(0, h.cdS1 - dt);
      if (h.cdS2 > 0) h.cdS2 = Math.max(0, h.cdS2 - dt);
      if (h.cdS3 > 0) h.cdS3 = Math.max(0, h.cdS3 - dt);
      if (h.cdFlash > 0) h.cdFlash = Math.max(0, h.cdFlash - dt);
      if (h.cdHeal > 0) h.cdHeal = Math.max(0, h.cdHeal - dt);
      if (h.cdRecall > 0) h.cdRecall = Math.max(0, h.cdRecall - dt);
      if (h.aiSkillLock > 0) h.aiSkillLock = Math.max(0, h.aiSkillLock - dt);
      if (h.hitFlash > 0) h.hitFlash = Math.max(0, h.hitFlash - dt);
      if (h.multiKillWindow > 0) {
        h.multiKillWindow = Math.max(0, h.multiKillWindow - dt);
        if (h.multiKillWindow === 0) h.multiKillCount = 0;
      }
      if (h.shieldTimer > 0) {
        h.shieldTimer -= dt;
        if (h.shieldTimer <= 0) h.shield = 0;
      }
      if (h.slowTimer > 0) h.slowTimer = Math.max(0, h.slowTimer - dt);
      if (h.speedBoostTimer > 0) h.speedBoostTimer = Math.max(0, h.speedBoostTimer - dt);
      if (h.revealTimer > 0) h.revealTimer = Math.max(0, h.revealTimer - dt);

      // Fountain rapid regeneration
      const myFountain = FOUNTAIN_DEFS[h.team];
      if (Math.hypot(h.x - myFountain.x, h.z - myFountain.z) <= myFountain.radius) {
        if (h.hp < h.maxHp) {
          h.hp = Math.min(h.maxHp, h.hp + Math.round(h.maxHp * 0.22 * dt));
        }
      }

      // Recall completion check
      if (h.recallChannel > 0) {
        if (Math.hypot(h.moveInputX, h.moveInputZ) > 0.18 || h.dashTimer > 0) {
          h.recallChannel = 0;
        } else {
          h.recallChannel -= dt;
          if (h.recallChannel <= 0) {
            h.recallChannel = 0;
            h.x = myFountain.x + (h.team === 0 ? 1.5 : -1.5);
            h.z = myFountain.z;
            h.hp = h.maxHp;
            this.vfx.spawnLightPillar(h.x, h.z, 1.1, 11, 0x38e8ff, 0.5, 0);
            this.sfx.play("heal", 1.0);
          }
        }
      }

      // Airborne knock-up physics (`击飞`)
      if (h.airborneY > 0 || h.airborneVel !== 0) {
        h.airborneY += h.airborneVel * dt;
        h.airborneVel -= 24.0 * dt;
        if (h.airborneY <= 0) {
          h.airborneY = 0;
          h.airborneVel = 0;
        }
      }

      if (h.stunTimer > 0) {
        h.stunTimer = Math.max(0, h.stunTimer - dt);
        h.moveSpeedCur = 0;
      } else if (h.dashTimer > 0) {
        h.dashTimer -= dt;
        h.x += h.dashVx * dt;
        h.z += h.dashVz * dt;
        h.moveSpeedCur = Math.hypot(h.dashVx, h.dashVz);
        h.dashGhostTick -= dt;
        if (h.dashGhostTick <= 0) {
          h.dashGhostTick = 0.055;
          this.vfx.spawnDashGhost(h.x, h.groundY, h.z, h.facing, 1.05, h.team === 0 ? 0x38e8ff : 0xf43f5e);
        }
      } else {
        if (!h.isPlayer) {
          updateHeroAI(h, this, dt);
        }
        const inLen = Math.min(1, Math.hypot(h.moveInputX, h.moveInputZ));
        if (inLen > 0.08) {
          let spd = h.baseMoveSpeed * inLen;
          if (h.slowTimer > 0) spd *= 1 - h.slowPct;
          if (h.speedBoostTimer > 0) spd *= 1.26;
          const mx = (h.moveInputX / (inLen || 1)) * spd;
          const mz = (h.moveInputZ / (inLen || 1)) * spd;
          h.x += mx * dt;
          h.z += mz * dt;
          h.moveSpeedCur = spd;

          // Smooth shortest-angle atan2 facing interpolation (§3.1)
          const targetYaw = Math.atan2(mx, mz);
          h.facing = lerpAngle(h.facing, targetYaw, 1 - Math.exp(-16 * dt));
        } else {
          h.moveSpeedCur = 0;
        }
      }

      this._clampToPlayableBounds(h);
      h.groundY = Math.max(-0.22, this.arena.terrainHeightAt(h.x, h.z));

      // Bush stealth occupancy
      h.inBush = this.arena.findBushAt(h.x, h.z);
      if (h.inBush >= 0 && h.team === playerTeam) {
        this.arena.bushes[h.inBush].allyOccupied = 1;
      }
    }

    // Resolve mutual bush reveal (if enemies share the same bush, both see each other!)
    for (let i = 0; i < this.heroes.length; i++) {
      const h = this.heroes[i];
      if (!h.alive || h.inBush < 0) {
        h.revealedToEnemy = true;
        continue;
      }
      let enemyInSameBush = false;
      for (let j = 0; j < this.heroes.length; j++) {
        const o = this.heroes[j];
        if (o.alive && o.team !== h.team && o.inBush === h.inBush) {
          enemyInSameBush = true;
          break;
        }
      }
      h.revealedToEnemy = h.revealTimer > 0 || enemyInSameBush;
    }

    // 3. Update Minions
    for (let i = 0; i < this.minions.length; i++) {
      const m = this.minions[i];
      if (!m.alive) continue;
      if (m.airborneTimer > 0) m.airborneTimer = Math.max(0, m.airborneTimer - dt);
      if (m.airborneY > 0 || m.airborneVel !== 0) {
        m.airborneY += m.airborneVel * dt;
        m.airborneVel -= 24.0 * dt;
        if (m.airborneY <= 0) {
          m.airborneY = 0;
          m.airborneVel = 0;
        }
      }
      updateMinionAI(m, this, dt);
      this._clampToPlayableBounds(m);
      m.groundY = Math.max(-0.22, this.arena.terrainHeightAt(m.x, m.z));
    }

    // 4. Circle Collision Separation (Heroes, Minions, Towers/Crystals — zero overlap!)
    this._resolveCollisions();

    // 5. Update Defense Towers & Base Crystals (Aggro priority: Minions > Heroes, unless hero triggered aggro!)
    for (let i = 0; i < this.structures.length; i++) {
      const st = this.structures[i];
      if (!st.alive) continue;
      if (st.cdAtk > 0) st.cdAtk = Math.max(0, st.cdAtk - dt);
      if (st.aggroLockTimer > 0) st.aggroLockTimer = Math.max(0, st.aggroLockTimer - dt);

      // Validate current locked target remains alive, visible & within range
      if (st.lockedTarget) {
        const t = st.lockedTarget;
        const d = Math.hypot(t.x - st.x, t.z - st.z);
        if (!t.alive || d > st.range || !this.isUnitVisibleToTeam(t, st.team)) {
          st.lockedTarget = null;
          st.aggroLockTimer = 0;
        } else if (t.isHero && st.aggroLockTimer <= 0) {
          // If hero didn't attack an enemy hero recently, check if minions are available to tank
          const minionCand = this._findNearestEnemyMinionInStructure(st);
          if (minionCand) st.lockedTarget = minionCand;
        }
      }

      if (!st.lockedTarget) {
        // Priority 1: Enemy Minion in range; Priority 2: Enemy Hero in range (§3.3)
        st.lockedTarget = this._findNearestEnemyMinionInStructure(st) || this._findNearestEnemyHeroInStructure(st);
        if (st.lockedTarget && st.lockedTarget.isPlayer) {
          this.sfx.play("tower_warn", 1.0);
        }
      }

      if (st.lockedTarget && st.cdAtk <= 0) {
        st.cdAtk = 1.28;
        const pr = this._allocProjectile();
        if (pr) {
          pr.active = true;
          pr.kind = "tower";
          pr.team = st.team;
          pr.owner = st;
          pr.homingTarget = st.lockedTarget;
          pr.x = st.x;
          pr.y = st.kind === "crystal" ? 3.25 : 4.45;
          pr.z = st.z;
          pr.speed = 18.5;
          const dx = st.lockedTarget.x - st.x;
          const dz = st.lockedTarget.z - st.z;
          const dl = Math.hypot(dx, dz) || 1;
          pr.vx = (dx / dl) * pr.speed;
          pr.vz = (dz / dl) * pr.speed;
          pr.radius = 0.55;
          pr.dmg = st.atk;
          pr.pierce = false;
          pr.hitMask = 0;
          pr.age = 0;
          pr.maxAge = 1.3;
          pr.roll = 0;
          pr.color = st.team === 0 ? 0x38e8ff : 0xff453a;
        }
        this.sfx.play("tower_shot", this._soundAtten(st.x, st.z));
      }
    }

    // 6. Advance Projectiles & Hit Detection
    this._stepProjectiles(dt);

    // 7. Process Delayed AoE Strikes (Dash arrival whirl & Ult Starfall ground slam!)
    this._stepDelayedStrikes(dt, renderer);
  }

  _findNearestEnemyMinionInStructure(st) {
    let best = null;
    let bestD = st.range;
    for (let i = 0; i < this.minions.length; i++) {
      const m = this.minions[i];
      if (!m.alive || m.team === st.team) continue;
      const d = Math.hypot(m.x - st.x, m.z - st.z);
      if (d <= bestD) {
        bestD = d;
        best = m;
      }
    }
    return best;
  }

  _findNearestEnemyHeroInStructure(st) {
    let best = null;
    let bestD = st.range;
    for (let i = 0; i < this.heroes.length; i++) {
      const h = this.heroes[i];
      if (!h.alive || h.team === st.team || !this.isUnitVisibleToTeam(h, st.team)) continue;
      const d = Math.hypot(h.x - st.x, h.z - st.z);
      if (d <= bestD) {
        bestD = d;
        best = h;
      }
    }
    return best;
  }

  _stepProjectiles(dt) {
    for (let i = 0; i < this.projectiles.length; i++) {
      const pr = this.projectiles[i];
      if (!pr.active) continue;
      pr.age += dt;
      if (pr.age >= pr.maxAge) {
        pr.active = false;
        continue;
      }

      // Homing steering for basic ranged attacks & tower shots
      if (pr.homingTarget) {
        if (!pr.homingTarget.alive) {
          pr.active = false;
          continue;
        }
        const tx = pr.homingTarget.x;
        const ty = (pr.homingTarget.airborneY || 0) + 1.1;
        const tz = pr.homingTarget.z;
        const dx = tx - pr.x;
        const dy = ty - pr.y;
        const dz = tz - pr.z;
        const dist = Math.hypot(dx, dy, dz);
        if (dist <= pr.speed * dt + 0.55) {
          this.applyDamage(pr.owner, pr.homingTarget, pr.dmg, Boolean(pr.owner && pr.owner.isHero && pr.kind !== "tower"));
          pr.active = false;
          continue;
        }
        pr.vx = (dx / dist) * pr.speed;
        pr.vy = (dy / dist) * pr.speed;
        pr.vz = (dz / dist) * pr.speed;
        pr.x += pr.vx * dt;
        pr.y += pr.vy * dt;
        pr.z += pr.vz * dt;
        continue;
      }

      // Skillshot wave / bolt linear flight
      pr.x += pr.vx * dt;
      pr.z += pr.vz * dt;

      // Hit enemy heroes
      for (let hIdx = 0; hIdx < this.heroes.length; hIdx++) {
        const h = this.heroes[hIdx];
        if (!h.alive || h.team === pr.team) continue;
        const bit = 1 << (hIdx & 30);
        if (pr.pierce && (pr.hitMask & bit) !== 0) continue;
        const d = Math.hypot(h.x - pr.x, h.z - pr.z);
        if (d <= pr.radius + h.radius) {
          this.applyDamage(pr.owner, h, pr.dmg, true);
          if (pr.pierce) {
            pr.hitMask |= bit;
          } else {
            pr.active = false;
            break;
          }
        }
      }
      if (!pr.active) continue;

      // Hit enemy minions
      for (let mIdx = 0; mIdx < this.minions.length; mIdx++) {
        const m = this.minions[mIdx];
        if (!m.alive || m.team === pr.team) continue;
        const d = Math.hypot(m.x - pr.x, m.z - pr.z);
        if (d <= pr.radius + m.radius) {
          this.applyDamage(pr.owner, m, Math.round(pr.dmg * 0.85), false);
          if (!pr.pierce) {
            pr.active = false;
            break;
          }
          // Avoid hitting same minion repeatedly by nudging minion slightly or marking
          m.x += (pr.vx / pr.speed) * 0.32;
          m.z += (pr.vz / pr.speed) * 0.32;
        }
      }
    }
  }

  _stepDelayedStrikes(dt, renderer) {
    for (let i = 0; i < this.delayedStrikes.length; i++) {
      const ds = this.delayedStrikes[i];
      if (!ds.active) continue;
      ds.timer -= dt;
      if (ds.followCaster && ds.caster && ds.caster.alive) {
        ds.x = ds.caster.x;
        ds.z = ds.caster.z;
      }
      if (ds.timer > 0) continue;
      ds.active = false;

      if (ds.caster && !ds.caster.alive) continue;

      // Visual shockwave slash ring + particle burst + camera micro-shake (§2.2, §3.2)
      this.vfx.spawnSlash(ds.x, 0.35, ds.z, 0, ds.radius, ds.color, 0.34, 10.0, 0);
      this.vfx.spawnBurst(ds.x, 0.7, ds.z, ds.knockupDur > 0 ? 22 : 12, ds.color, 7.2, 1.2);
      if (ds.shake > 0 && renderer) {
        renderer.triggerShake(ds.shake, 0.16);
      }

      // Apply AoE damage, slow, and airborne knock-up (`击飞`)
      for (let hIdx = 0; hIdx < this.heroes.length; hIdx++) {
        const h = this.heroes[hIdx];
        if (!h.alive || h.team === ds.team) continue;
        if (Math.hypot(h.x - ds.x, h.z - ds.z) <= ds.radius + h.radius) {
          this.applyDamage(ds.caster, h, ds.dmg, true, ds.knockupDur > 0);
          if (h.alive) {
            if (ds.knockupDur > 0) {
              h.stunTimer = Math.max(h.stunTimer, ds.knockupDur);
              h.airborneVel = 9.6;
              h.airborneY = Math.max(h.airborneY, 0.08);
            }
            if (ds.slowDur > 0) {
              h.slowTimer = Math.max(h.slowTimer, ds.slowDur);
              h.slowPct = Math.max(h.slowPct, ds.slowPct || 0.35);
            }
          }
        }
      }

      for (let mIdx = 0; mIdx < this.minions.length; mIdx++) {
        const m = this.minions[mIdx];
        if (!m.alive || m.team === ds.team) continue;
        if (Math.hypot(m.x - ds.x, m.z - ds.z) <= ds.radius + m.radius) {
          this.applyDamage(ds.caster, m, ds.dmg, false);
          if (m.alive && ds.knockupDur > 0) {
            m.airborneTimer = ds.knockupDur;
            m.airborneVel = 8.4;
            m.airborneY = 0.06;
          }
        }
      }
    }
  }

  _clampToPlayableBounds(u) {
    if (u.x < -57.5) u.x = -57.5;
    if (u.x > 57.5) u.x = 57.5;
    if (u.z < -31.0) u.z = -31.0;
    if (u.z > 31.0) u.z = 31.0;

    // Canyon outer rock walls (dLane <= 18.5)
    const dLane = distToLane(u.x, u.z);
    if (dLane > 17.5) {
      const targetZ = laneCenterZ(u.x);
      const sign = u.z >= targetZ ? 1 : -1;
      u.z = targetZ + sign * 17.5 * Math.hypot(1, -0.15);
    }
  }

  _resolveCollisions() {
    // 1. Hero <-> Hero separation
    for (let i = 0; i < this.heroes.length; i++) {
      const a = this.heroes[i];
      if (!a.alive) continue;
      for (let j = i + 1; j < this.heroes.length; j++) {
        const b = this.heroes[j];
        if (!b.alive) continue;
        const minR = a.radius + b.radius;
        const dx = b.x - a.x;
        const dz = b.z - a.z;
        const d2 = dx * dx + dz * dz;
        if (d2 < minR * minR) {
          const d = Math.sqrt(d2) || 0.01;
          const push = (minR - d) * 0.5;
          const nx = dx / d;
          const nz = dz / d;
          a.x -= nx * push;
          a.z -= nz * push;
          b.x += nx * push;
          b.z += nz * push;
        }
      }

      // Hero <-> Structure solid collision
      for (let s = 0; s < this.structures.length; s++) {
        const st = this.structures[s];
        if (!st.alive) continue;
        const minR = a.radius + st.radius;
        const dx = a.x - st.x;
        const dz = a.z - st.z;
        const d2 = dx * dx + dz * dz;
        if (d2 < minR * minR) {
          const d = Math.sqrt(d2) || 0.01;
          const push = minR - d;
          a.x += (dx / d) * push;
          a.z += (dz / d) * push;
        }
      }
    }

    // 2. Minion <-> Minion & Structure separation
    for (let i = 0; i < this.minions.length; i++) {
      const a = this.minions[i];
      if (!a.alive) continue;
      for (let j = i + 1; j < this.minions.length; j++) {
        const b = this.minions[j];
        if (!b.alive) continue;
        const minR = a.radius + b.radius;
        const dx = b.x - a.x;
        const dz = b.z - a.z;
        const d2 = dx * dx + dz * dz;
        if (d2 < minR * minR) {
          const d = Math.sqrt(d2) || 0.01;
          const push = (minR - d) * 0.5;
          const nx = dx / d;
          const nz = dz / d;
          a.x -= nx * push;
          a.z -= nz * push;
          b.x += nx * push;
          b.z += nz * push;
        }
      }
      for (let s = 0; s < this.structures.length; s++) {
        const st = this.structures[s];
        if (!st.alive) continue;
        const minR = a.radius + st.radius;
        const dx = a.x - st.x;
        const dz = a.z - st.z;
        const d2 = dx * dx + dz * dz;
        if (d2 < minR * minR) {
          const d = Math.sqrt(d2) || 0.01;
          const push = minR - d;
          a.x += (dx / d) * push;
          a.z += (dz / d) * push;
        }
      }
    }
  }

  updateVisuals(dt, focusX = 0, focusZ = 0, lockTarget = null) {
    const viewerTeam = this.player ? this.player.team : 0;
    this.heroRenderer.update(this.heroes, dt, viewerTeam, focusX, focusZ);
    this.minionRenderer.update(this.minions, dt, focusX, focusZ);
    this.blobShadows.update(
      this.heroes,
      this.minions,
      this.structures,
      viewerTeam,
      focusX,
      focusZ,
      lockTarget,
      this.matchTime
    );
  }
}

function lerpAngle(a, b, t) {
  let diff = ((b - a + Math.PI) % (Math.PI * 2)) - Math.PI;
  if (diff < -Math.PI) diff += Math.PI * 2;
  return a + diff * t;
}
