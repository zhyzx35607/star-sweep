// 病毒飞行路径求值器（2026-09-26 出怪复杂化）
//
// 从 spawnDirective.ts 拆出：它是**纯词汇表**（只依赖 types.ts），World 每帧要调用它，
// 若让 world.ts 直接 import spawnDirective，会把那 1161 行编排层（本次重构中拟删除的
// 部分）一起拖进小程序包体；单独成模块后依赖方向单向、包体不含死代码。
//
// 关键约束：**全部状态自累加，不读世界时钟**。
// 旧实现用 nowMs 算相位（drift/orbit/hover），这会让同一条路径在不同帧率、不同入场
// 时刻下走出不同轨迹，也无法做"同 dt 序列必然同轨迹"的回归。改为 state 累加后，
// 给定 (path, dt 序列) 轨迹唯一确定。

import { MotionPath } from './types'

export interface PathHost {
  x: number; y: number; vx: number; vy: number; r: number
  speed: number
  /** 屏幕高 */
  H: number
  /** 出生后经过的秒数（由调用方用 state.age 累加；本模块只读） */
  ageSec: number
  /** 运动路径内部状态钩子（相位累加、已触发标记等） */
  state: Record<string, number>
}

/**
 * 每帧调用；path 为空或 straight 时零开销返回（调用方应先用 `v.path && v.path.kind!=='straight'` 早退）。
 * @param host 病毒实体的可变视图
 * @param dt 秒
 */
export function stepMotionPath(host: PathHost, path: MotionPath | undefined, dt: number): void {
  if (!path || path.kind === 'straight') return
  const st = host.state
  switch (path.kind) {
    case 'drift': {
      // 横向正弦：相位由出生后经过的时间累加，不读世界时钟
      const periodSec = Math.max(0.001, path.periodMs / 1000)
      const phase = (host.ageSec / periodSec) * Math.PI * 2
      const targetVx = Math.cos(phase) * path.amplitude * 2 * Math.PI / periodSec
      host.vx += (targetVx - host.vx) * Math.min(1, dt * 6)
      // 横摆不豁免下压（2026-09-28 用户反馈「病毒左右平移、对玩家没有威胁」）：
      // 纵向不足基准速度 80% 时快速收敛补足——横摆变成蛇形下压。只拉 vy≥0 的不足段，
      // 被弹飞（knockUpVirus 写负 vy 向上）期间不干预，反制手感不受损。
      const descent = host.speed * 0.8
      if (host.vy >= 0 && host.vy < descent) host.vy += (descent - host.vy) * Math.min(1, dt * 8)
      break
    }
    case 'dive': {
      const trigger = host.H * path.triggerYRatio
      if (host.y >= trigger && st.dived !== 1) {
        st.dived = 1
        host.vx *= path.mul
        host.vy *= path.mul
      }
      break
    }
    case 'hover': {
      const holdY = host.H * path.holdYRatio
      if (host.y >= holdY && st.hovering !== 1) st.hovering = 1
      if (st.hovering === 1 && (st.hoverMs ?? 0) < path.holdMs) {
        st.hoverMs = (st.hoverMs ?? 0) + dt * 1000
        host.vx *= 0.12
        host.vy *= 0.12
      }
      break
    }
    case 'weave': {
      const trigger = host.H * path.triggerYRatio
      if (host.y >= trigger && st.weaved !== 1) {
        st.weaved = 1
        const dir = host.vx >= 0 ? 1 : -1
        host.vx = dir * path.lateralSpeed
        // 回旋后保留 60% 纵向（旧 25% 让怪近乎横漂不动，2026-09-28 用户反馈上调）
        host.vy = Math.abs(host.vy) * 0.6
      }
      break
    }
    case 'ramp': {
      const k = Math.pow(path.accelPerSec, dt)
      const target = host.speed * path.cap
      // cap 钳双轴（2026-09-28 修复：旧实现只钳 vy，vx 指数发散——墙壁反弹永不
      // 出屏的怪 60s 后横向速度 ×118，两墙间瞬移不可命中且威胁关卡收敛）
      host.vx = Math.max(-target, Math.min(target, host.vx * k))
      host.vy = Math.min(target, host.vy * k)
      break
    }
    case 'orbit': {
      // 绕行：相位自累加；同时持续下沉，避免原地打转永不出屏
      // （2026-09-28 用户反馈「不往下压没威胁」：下沉分量 0.35→0.65 倍基准速度）
      const rr = Math.max(1, path.radius + host.r)
      const w = (host.speed / rr) * path.dir
      st.orbitPhase = (st.orbitPhase ?? 0) + w * dt
      host.vx = -Math.sin(st.orbitPhase) * host.speed * path.dir
      host.vy = Math.abs(Math.cos(st.orbitPhase)) * host.speed * 0.3 + host.speed * 0.35
      break
    }
  }
  // 纵向硬保底（2026-09-28 用户定稿「病毒必须至少上下运动，完全横向屁用没有」）：
  // 任何路径怪在非弹飞状态下（vy≥0，knockUpVirus 弹飞写负 vy）纵向分量不得低于
  // 基准速度 45%——hover 悬停变缓慢下压、weave 低 vy 侧翼怪被托底，横漂彻底杜绝。
  const minVy = host.speed * 0.45
  if (host.vy >= 0 && host.vy < minVy) host.vy = minVy
}
