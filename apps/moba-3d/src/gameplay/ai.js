// 5v5 & 10v10 MOBA Behavior Tree AI (Heroes & Minion Waves).
// States: Retreat -> AvoidTower -> EngageHero / KiteStrafe -> PushLane (Zero heap allocation per tick).
import { FOUNTAIN_DEFS, laneCenterZ } from "../engine/arena.js";
import { getSkillSpec } from "./skills.js";

export function updateHeroAI(hero, world, dt) {
  if (!hero.alive || hero.isPlayer || hero.stunTimer > 0) return;

  hero.aiThinkTimer -= dt;
  const teamDir = hero.team === 0 ? 1 : -1;
  const myFountain = FOUNTAIN_DEFS[hero.team];
  const hpPct = hero.hp / hero.maxHp;

  // 1. Check if an enemy tower is currently locking onto this hero or if diving without minions
  let inDangerTower = null;
  for (let i = 0; i < world.structures.length; i++) {
    const st = world.structures[i];
    if (!st.alive || st.team === hero.team) continue;
    const dist = Math.hypot(hero.x - st.x, hero.z - st.z);
    if (dist < st.range + 0.65) {
      if (st.lockedTarget === hero || countAlliedMinionsNearStructure(world, hero.team, st) === 0) {
        inDangerTower = st;
        break;
      }
    }
  }

  // 2. Retreat state: low HP (< 26%), or healing back up in fountain (< 86%)
  const distToFountain = Math.hypot(hero.x - myFountain.x, hero.z - myFountain.z);
  if (hpPct < 0.26 || (hero.aiState === "Retreat" && hpPct < 0.85 && distToFountain < 14)) {
    hero.aiState = "Retreat";
    if (hpPct < 0.35 && hero.cdHeal <= 0) {
      world.castHeal(hero);
    }
    const rx = myFountain.x - hero.x;
    const rz = myFountain.z - hero.z;
    const rl = Math.hypot(rx, rz);
    if (rl > 1.5) {
      const dx = rx / rl;
      const dz = rz / rl;
      if (hpPct < 0.22 && hero.cdS2 <= 0) {
        world.castSkill(hero, "s2", dx, dz, 5.8);
      }
      hero.moveInputX = dx;
      hero.moveInputZ = dz;
    } else {
      hero.moveInputX = 0;
      hero.moveInputZ = 0;
    }
    return;
  }

  // 3. AvoidTower state: pull back immediately out of enemy tower range when unescorted/targeted
  if (inDangerTower) {
    hero.aiState = "AvoidTower";
    const awayX = -teamDir;
    const targetX = inDangerTower.x + awayX * (inDangerTower.range + 2.2);
    const targetZ = laneCenterZ(targetX) + hero.laneOffsetZ * 0.5;
    const dx = targetX - hero.x;
    const dz = targetZ - hero.z;
    const dl = Math.hypot(dx, dz) || 1;
    hero.moveInputX = dx / dl;
    hero.moveInputZ = dz / dl;
    return;
  }

  // 4. Scan visible enemy heroes & minions/structures
  const enemyHero = world.findBestVisibleEnemyHero(hero, 13.0);
  const isRanged = hero.classId === "mage" || hero.classId === "marksman";

  if (enemyHero) {
    const dx = enemyHero.x - hero.x;
    const dz = enemyHero.z - hero.z;
    const dist = Math.hypot(dx, dz) || 0.01;
    const nx = dx / dist;
    const nz = dz / dist;

    // Avoid walking blindly into an unescorted enemy tower to chase
    const chaseX = hero.x + nx * 2.5;
    const chaseZ = hero.z + nz * 2.5;
    const wouldDiveUnsafe = isPointInsideUnescortedEnemyTower(world, hero.team, chaseX, chaseZ);

    // Try casting Ult / Skill 1 / Skill 2 with slight staggered reaction
    if (hero.aiSkillLock <= 0) {
      const s3 = getSkillSpec(hero.classId, "s3");
      const s1 = getSkillSpec(hero.classId, "s1");
      const s2 = getSkillSpec(hero.classId, "s2");

      if (
        hero.cdS3 <= 0 &&
        dist <= s3.maxRange &&
        (enemyHero.hp / enemyHero.maxHp < 0.68 || world.countEnemyHeroesNear(hero.team, enemyHero.x, enemyHero.z, 4.5) >= 2) &&
        (!s3.leapToTarget || !wouldDiveUnsafe)
      ) {
        world.castSkill(hero, "s3", nx, nz, Math.min(dist, s3.maxRange));
        hero.aiSkillLock = 0.55;
        return;
      }
      if (hero.cdS1 <= 0 && dist <= s1.maxRange * 0.94) {
        world.castSkill(hero, "s1", nx, nz, dist);
        hero.aiSkillLock = 0.45;
      } else if (
        hero.cdS2 <= 0 &&
        !isRanged &&
        dist <= s2.maxRange + 1.4 &&
        dist > 2.0 &&
        !wouldDiveUnsafe
      ) {
        world.castSkill(hero, "s2", nx, nz, Math.min(dist, s2.maxRange));
        hero.aiSkillLock = 0.48;
      } else if (hero.cdS2 <= 0 && isRanged && dist < 3.6) {
        // Ranged hero dashes backward to kite melee threat!
        world.castSkill(hero, "s2", -nx, -nz, 5.2);
        hero.aiSkillLock = 0.45;
      }
    }

    // KiteStrafe for Mage/Marksman vs EngageHero for Melee
    if (isRanged) {
      hero.aiState = "KiteStrafe";
      const desired = hero.attackRange * 0.84;
      if (dist < desired - 1.8) {
        // Step back while weaving attacks
        hero.moveInputX = -nx * 0.85 - nz * 0.35 * hero.strafeSign;
        hero.moveInputZ = -nz * 0.85 + nx * 0.35 * hero.strafeSign;
      } else if (dist > hero.attackRange * 0.94 && !wouldDiveUnsafe) {
        hero.moveInputX = nx;
        hero.moveInputZ = nz;
      } else {
        // Lateral micro-strafe + fire basic attack
        hero.moveInputX = -nz * 0.55 * hero.strafeSign;
        hero.moveInputZ = nx * 0.55 * hero.strafeSign;
        if (hero.cdAtk <= 0) world.performBasicAttack(hero, enemyHero);
      }
      if (dist <= hero.attackRange && hero.cdAtk <= 0) {
        world.performBasicAttack(hero, enemyHero);
      }
      return;
    } else {
      hero.aiState = "EngageHero";
      if (dist > hero.attackRange * 0.86) {
        if (!wouldDiveUnsafe) {
          hero.moveInputX = nx - nz * 0.18 * hero.strafeSign;
          hero.moveInputZ = nz + nx * 0.18 * hero.strafeSign;
        } else {
          hero.moveInputX = 0;
          hero.moveInputZ = 0;
        }
      } else {
        hero.moveInputX = -nz * 0.32 * hero.strafeSign;
        hero.moveInputZ = nx * 0.32 * hero.strafeSign;
        if (hero.cdAtk <= 0) world.performBasicAttack(hero, enemyHero);
      }
      return;
    }
  }

  // 5. PushLane: attack nearest enemy minion or escorted enemy structure, or advance along mid-lane
  hero.aiState = "PushLane";
  const laneTarget = world.findNearestLaneTarget(hero, 11.5);
  if (laneTarget) {
    const isStruct = Boolean(laneTarget.isStructure);
    if (isStruct && countAlliedMinionsNearStructure(world, hero.team, laneTarget) === 0) {
      // Wait just outside enemy tower range for allied minion wave!
      const holdX = laneTarget.x - teamDir * (laneTarget.range + 1.8);
      const holdZ = laneCenterZ(holdX) + hero.laneOffsetZ;
      const hx = holdX - hero.x;
      const hz = holdZ - hero.z;
      const hl = Math.hypot(hx, hz);
      if (hl > 0.8) {
        hero.moveInputX = hx / hl;
        hero.moveInputZ = hz / hl;
      } else {
        hero.moveInputX = 0;
        hero.moveInputZ = 0;
      }
      return;
    }

    const dx = laneTarget.x - hero.x;
    const dz = laneTarget.z - hero.z;
    const dist = Math.hypot(dx, dz) || 0.01;
    const stopDist = hero.attackRange * 0.86 + (laneTarget.radius || 0.5);
    if (dist > stopDist) {
      hero.moveInputX = dx / dist;
      hero.moveInputZ = dz / dist;
    } else {
      hero.moveInputX = 0;
      hero.moveInputZ = 0;
      if (hero.cdAtk <= 0) {
        world.performBasicAttack(hero, laneTarget);
      }
      // Clear minion wave faster with Skill 1 occasionally
      if (!isStruct && hero.cdS1 <= 0 && hero.aiSkillLock <= 0) {
        world.castSkill(hero, "s1", dx / dist, dz / dist, dist);
        hero.aiSkillLock = 0.8;
      }
    }
    return;
  }

  // Advance along mid-lane toward enemy crystal
  const goalX = teamDir * 44;
  const wpX = Math.max(-46, Math.min(46, hero.x + teamDir * 9.0));
  const wpZ = laneCenterZ(wpX) + hero.laneOffsetZ;
  if (Math.abs(goalX - hero.x) > 3.0) {
    const dx = wpX - hero.x;
    const dz = wpZ - hero.z;
    const dl = Math.hypot(dx, dz) || 1;
    hero.moveInputX = dx / dl;
    hero.moveInputZ = dz / dl;
  } else {
    hero.moveInputX = 0;
    hero.moveInputZ = 0;
  }
}

export function updateMinionAI(minion, world, dt) {
  if (!minion.alive) return;
  if (minion.attackAnim > 0) {
    minion.attackAnim = Math.max(0, minion.attackAnim - dt);
  }
  if (minion.cdAtk > 0) {
    minion.cdAtk = Math.max(0, minion.cdAtk - dt);
  }
  if (minion.airborneTimer > 0) {
    minion.moving = false;
    return;
  }

  // Find nearest enemy minion, hero, or structure within aggro radius (8.5)
  const target = world.findMinionTarget(minion, 8.5);
  const teamDir = minion.team === 0 ? 1 : -1;

  if (target) {
    const dx = target.x - minion.x;
    const dz = target.z - minion.z;
    const dist = Math.hypot(dx, dz) || 0.01;
    const reach = minion.attackRange + (target.radius || 0.5);
    minion.facing = Math.atan2(dx, dz);

    if (dist > reach) {
      minion.moving = true;
      minion.x += (dx / dist) * minion.moveSpeed * dt;
      minion.z += (dz / dist) * minion.moveSpeed * dt;
    } else {
      minion.moving = false;
      if (minion.cdAtk <= 0) {
        minion.cdAtk = minion.isCaster ? 1.25 : 1.05;
        minion.attackAnim = 0.25;
        world.performMinionAttack(minion, target);
      }
    }
    return;
  }

  // March along mid-lane toward enemy crystal
  const nextX = Math.max(-46, Math.min(46, minion.x + teamDir * 6.0));
  const nextZ = laneCenterZ(nextX) + minion.laneSlotZ;
  const dx = nextX - minion.x;
  const dz = nextZ - minion.z;
  const dl = Math.hypot(dx, dz) || 1;
  minion.moving = true;
  minion.facing = Math.atan2(dx, dz);
  minion.x += (dx / dl) * minion.moveSpeed * dt;
  minion.z += (dz / dl) * minion.moveSpeed * dt;
}

function countAlliedMinionsNearStructure(world, team, st) {
  let count = 0;
  const r2 = (st.range + 0.5) * (st.range + 0.5);
  for (let i = 0; i < world.minions.length; i++) {
    const m = world.minions[i];
    if (!m.alive || m.team !== team) continue;
    const dx = m.x - st.x;
    const dz = m.z - st.z;
    if (dx * dx + dz * dz <= r2) count++;
  }
  return count;
}

function isPointInsideUnescortedEnemyTower(world, myTeam, px, pz) {
  for (let i = 0; i < world.structures.length; i++) {
    const st = world.structures[i];
    if (!st.alive || st.team === myTeam) continue;
    const d = Math.hypot(px - st.x, pz - st.z);
    if (d < st.range + 0.4 && countAlliedMinionsNearStructure(world, myTeam, st) === 0) {
      return true;
    }
  }
  return false;
}
