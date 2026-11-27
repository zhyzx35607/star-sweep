// 出怪阵型库（2026-09-15 重构）：5 种手写编队 → 30 基础形状 × 宽/层/朝向参数
// → 300+ 确定性命名矩阵（FORMATION_MATRIX）。生成器（levels.ts pickFormation）
// 按关卡随机流取名字，spawning.ts 按名字反解几何布点：
//   - 矩阵与布点确定性（模块加载时 Set 生成 + 字典序，无随机源），种子可复现；
//   - 编队成员同帧（stream 族由 gap 鱼贯）、编队 entry 不拆组（预算守恒）；
//   - 编队从屏幕外（负 y）入场，与散点场外入场同语义；
//   - 旧五名（line/vee/cross/ring/stream）均为矩阵成员且布点与 v2 逐位一致。
import type { GameWorld } from './world'
import type { FormationKind } from './types'

// ---- 30 基础形状 ----
export type FormationBase =
  // 横排族 line（4）：一横排均分屏宽；_dual 双行错层
  | 'line' | 'line_wide' | 'line_narrow' | 'line_dual'
  // 纵列族 column（3）：中线垂直接敌；_wide 双列；vanguard 斜向先锋列
  | 'column' | 'column_wide' | 'vanguard'
  // 斜线族 diag（3）：左上→右下 / 右上→左下 / 双斜交叉
  | 'diag_up' | 'diag_down' | 'diag_wide'
  // V 字族 vee（4）：顶点朝下 / 加宽 / 顶点朝上 / 翼距收窄
  | 'vee' | 'vee_wide' | 'vee_up' | 'vee_flash'
  // 楔形族 wedge（3）：三角阵列 / 加宽 / 倒楔
  | 'wedge' | 'wedge_wide' | 'wedge_up'
  // 交叉族 cross（3）：两列相对交叉下行 / 加宽 / 加高
  | 'cross' | 'cross_wide' | 'cross_tall'
  // 环形族 ring（4）：标准圆环 / 大圆 / 高圆 / 扁圆
  | 'ring' | 'ring_wide' | 'ring_tall' | 'ring_flat'
  // 网格族 grid（2）：双列网 / 宽网
  | 'grid' | 'grid_wide'
  // 弧形族 smile（2）：下凹 / 上凸
  | 'smile' | 'smile_up'
  // 纵队族 stream（2）：单列纵队（gap 鱼贯）/ 双列纵队
  | 'stream' | 'stream_dual'

export const FORMATION_BASES: readonly FormationBase[] = [
  'line', 'line_wide', 'line_narrow', 'line_dual',
  'column', 'column_wide', 'vanguard',
  'diag_up', 'diag_down', 'diag_wide',
  'vee', 'vee_wide', 'vee_up', 'vee_flash',
  'wedge', 'wedge_wide', 'wedge_up',
  'cross', 'cross_wide', 'cross_tall',
  'ring', 'ring_wide', 'ring_tall', 'ring_flat',
  'grid', 'grid_wide',
  'smile', 'smile_up',
  'stream', 'stream_dual',
]

export type FormationFamily =
  | 'line' | 'column' | 'diag' | 'vee' | 'wedge' | 'cross' | 'ring' | 'grid' | 'smile' | 'stream'

export interface ResolvedFormation {
  family: FormationFamily
  /** 最长前缀匹配到的基础形状名 */
  base: FormationBase
  /** 宽窄系数：_w=1.4 / 标准=1 / _n=0.6 */
  width: number
  /** 层数：1 / _2=2 / _3=3 */
  layer: number
  /** 平移朝向：_l 偏左 / _r 偏右 / 缺省中轴 */
  dir: 'l' | 'r' | 'c'
}

// ---- 基础形状元表（族 / 宽窄 / 层数） ----
const BASE_FAMILY: Record<FormationBase, FormationFamily> = {
  line: 'line', line_wide: 'line', line_narrow: 'line', line_dual: 'line',
  column: 'column', column_wide: 'column', vanguard: 'column',
  diag_up: 'diag', diag_down: 'diag', diag_wide: 'diag',
  vee: 'vee', vee_wide: 'vee', vee_up: 'vee', vee_flash: 'vee',
  wedge: 'wedge', wedge_wide: 'wedge', wedge_up: 'wedge',
  cross: 'cross', cross_wide: 'cross', cross_tall: 'cross',
  ring: 'ring', ring_wide: 'ring', ring_tall: 'ring', ring_flat: 'ring',
  grid: 'grid', grid_wide: 'grid',
  smile: 'smile', smile_up: 'smile',
  stream: 'stream', stream_dual: 'stream',
}
const BASE_WIDTH: Record<FormationBase, number> = {
  line: 1, line_wide: 1.4, line_narrow: 0.6, line_dual: 1,
  column: 1, column_wide: 1.4, vanguard: 1,
  diag_up: 1, diag_down: 1, diag_wide: 1.4,
  vee: 1, vee_wide: 1.4, vee_up: 1, vee_flash: 0.7,
  wedge: 1, wedge_wide: 1.4, wedge_up: 1,
  cross: 1, cross_wide: 1.4, cross_tall: 1,
  ring: 1, ring_wide: 1.4, ring_tall: 1, ring_flat: 1,
  grid: 1, grid_wide: 1.4,
  smile: 1, smile_up: 1,
  stream: 1, stream_dual: 1,
}
const BASE_LAYER: Record<FormationBase, number> = {
  line: 1, line_wide: 1, line_narrow: 1, line_dual: 2,
  column: 1, column_wide: 1, vanguard: 1,
  diag_up: 1, diag_down: 1, diag_wide: 1,
  vee: 1, vee_wide: 1, vee_up: 1, vee_flash: 1,
  wedge: 1, wedge_wide: 1, wedge_up: 1,
  cross: 1, cross_wide: 1, cross_tall: 1,
  ring: 1, ring_wide: 1, ring_tall: 1, ring_flat: 1,
  grid: 1, grid_wide: 1,
  smile: 1, smile_up: 1,
  stream: 1, stream_dual: 2,
}

// 基础名已自带某轴语义（line_wide 的 wide / line_dual 的 dual / smile_up 的 up…），
// 该轴在矩阵展开时折叠，避免生成 line_wide_w、vee_up_u 这类冗余参数名。
const SKIP_WIDTH = /(wide|narrow|flash)$/
const SKIP_LAYER = /(dual|tall|flat|2|3)$/
const SKIP_DIR = /(up|down)$/

// ---- 300+ 命名矩阵（模块加载时确定生成：Set 去重 + 字典序，无随机源）----
// 展开轴：宽（_w/_n）、层（_2/_3）、朝向（_l/_r）。五个旧名均为矩阵成员。
export const FORMATION_MATRIX: readonly FormationKind[] = (() => {
  const names = new Set<string>()
  for (const base of FORMATION_BASES) {
    const wAxis: ReadonlyArray<string> = SKIP_WIDTH.test(base) ? [''] : ['', '_w', '_n']
    const lAxis: ReadonlyArray<string> = SKIP_LAYER.test(base) ? [''] : ['', '_2', '_3']
    const dAxis: ReadonlyArray<string> = SKIP_DIR.test(base) ? [''] : ['', '_l', '_r']
    for (const w of wAxis) for (const l of lAxis) for (const d of dAxis) {
      names.add(w === '' && l === '' && d === '' ? base : `${base}_${w}_${l}_${d}`.replace(/_+/g, '_').replace(/^_|_$/g, ''))
    }
  }
  return [...names].sort()
})()

// 名字 → 基础形状：最长前缀匹配（基础名本身或基础名 + 参数尾缀）
export function baseOf(name: string): FormationBase {
  let best: FormationBase | undefined
  for (const base of FORMATION_BASES) {
    if (name === base || name.startsWith(base + '_')) {
      if (!best || base.length > best.length) best = base
    }
  }
  return best ?? 'line'
}

// 名字 → 布点参数：基础之上的宽/层/朝向尾缀逐 token 解析；未知 token 安全忽略
export function resolveFormation(name: string): ResolvedFormation {
  const base = baseOf(name)
  const family = BASE_FAMILY[base]
  let width = BASE_WIDTH[base]
  let layer = BASE_LAYER[base]
  let dir: 'l' | 'r' | 'c' = 'c'
  for (const tok of name.slice(base.length).split('_')) {
    if (tok === 'w') width = 1.4
    else if (tok === 'n') width = 0.6
    else if (tok === '2') layer = 2
    else if (tok === '3') layer = 3
    else if (tok === 'l') dir = 'l'
    else if (tok === 'r') dir = 'r'
  }
  return { family, base, width, layer, dir }
}

export function formationFamily(name: string): FormationFamily {
  return BASE_FAMILY[baseOf(name)]
}

// stream 族（含 stream_dual）成员由 gap 错帧鱼贯，不参与“同帧入场”判定
export function isStreamFamily(name: string): boolean {
  return formationFamily(name) === 'stream'
}

export function isRingFamily(name: string): boolean {
  return formationFamily(name) === 'ring'
}

// ---- 布点（确定性：只依赖队形名 / 屏幕尺寸 / 成员序号，无随机源）----
// 旧五名与 v2 逐位一致（既有测试直接断言坐标关系）；其余为参数化几何。
// 所有编队从屏幕外（负 y）入场；除 stream 族外成员同帧。
export function formationPoint(world: GameWorld, formation: FormationKind, i: number, count: number, r: number): { x: number; y: number } {
  const W = world.W
  const top = -r - 30 - (isRingFamily(formation) ? r : 0)
  const clampX = (x: number): number => Math.max(r, Math.min(W - r, x))

  // v2 细保：五名直通旧几何
  switch (formation) {
    case 'line': {
      // 顶部一横排，均分屏幕宽度
      const x = count <= 1 ? W / 2 : r + (W - 2 * r) * (i / (count - 1))
      return { x: clampX(x), y: top }
    }
    case 'vee': {
      // V 字顶点朝下（朝玩家），两翼向上展开
      const maxStep = Math.max(1, Math.ceil((count - 1) / 2))
      const dy = 54
      const dx = Math.min(70, (W / 2 - r) / maxStep)
      if (i === 0) return { x: clampX(W / 2), y: top + maxStep * dy }
      const step = Math.ceil(i / 2)
      const side = i % 2 === 1 ? -1 : 1
      return { x: clampX(W / 2 + side * step * dx), y: top + (maxStep - step) * dy }
    }
    case 'cross': {
      // 两列从左右上角出发交叉下行
      const side = i % 2 === 0 ? -1 : 1
      const k = Math.floor(i / 2)
      const x = side < 0 ? r + 8 + k * 26 : W - r - 8 - k * 26
      return { x: clampX(x), y: top + k * 46 }
    }
    case 'ring': {
      // 环形，圆心屏幕上部，成员均布
      const ringR = Math.min(W * 0.32, r * 2 + count * 14)
      const cx = W / 2
      const cy = top + ringR
      const angle = (Math.PI * 2 * i) / count - Math.PI / 2
      return { x: clampX(cx + ringR * Math.cos(angle)), y: Math.max(top, cy + ringR * Math.sin(angle) * 0.55) }
    }
    case 'stream':
      // 单列纵队，由短 gap 控制鱼贯节奏
      return { x: clampX(W / 2), y: top }
    default:
      break
  }

  // ---- 矩阵参数名：按 family 几何（宽/层/朝向参数化） ----
  const res = resolveFormation(formation)
  const pan = res.dir === 'l' ? -W * 0.1 : res.dir === 'r' ? W * 0.1 : 0
  const t = count <= 1 ? 0 : i / (count - 1)
  switch (res.family) {
    case 'line': {
      // 多行：行内均分屏宽（宽度系数拉伸/收窄），行间下移 64px
      const rows = Math.max(1, Math.min(count, res.layer))
      const perRow = Math.max(1, Math.ceil(count / rows))
      const row = Math.min(rows - 1, Math.floor(i / perRow))
      const col = i - row * perRow
      const rowCount = Math.min(perRow, count - row * perRow)
      const x = rowCount <= 1 ? W / 2 : r + (W - 2 * r) * Math.min(1.6, res.width) * (col / (rowCount - 1))
      return { x: clampX(x + pan), y: top + row * 64 }
    }
    case 'column': {
      // 纵列：单列中线垂直；column_wide 双列交替；vanguard 斜向先锋列
      if (res.base === 'vanguard') {
        return { x: clampX(W * (0.15 + 0.7 * t) + pan), y: top + t * 300 }
      }
      if (res.base === 'column_wide') {
        const x = i % 2 === 0 ? W * 0.3 : W * 0.7
        return { x: clampX(x + pan), y: top + Math.floor(i / 2) * 64 }
      }
      return { x: clampX(W / 2 + pan), y: top + i * 34 }
    }
    case 'diag': {
      // 斜线：up 从左上到右下、down 从右上到左下；wide 双线交错（V 型对冲）
      if (res.base === 'diag_wide') {
        const x = i % 2 === 0 ? W * 0.15 + (t / 2) * W * 0.7 : W * 0.85 - (t / 2) * W * 0.7
        return { x: clampX(x + pan), y: top + (i % 2 === 0 ? t * 240 : (1 - t) * 240) }
      }
      const dirSign = res.base === 'diag_down' ? -1 : 1
      const x0 = dirSign > 0 ? W * 0.15 : W * 0.85
      return { x: clampX(x0 + dirSign * t * W * 0.7 + pan), y: top + t * 260 }
    }
    case 'vee': {
      // V 字族：顶点在底（vee_up 反转至顶部），dx 随宽（width）缩放
      const maxStep = Math.max(1, Math.ceil((count - 1) / 2))
      const up = res.base === 'vee_up' || res.base === 'vee_flash'
      const dy = 54 * (res.base === 'vee_flash' ? 0.7 : 1)
      const dx = Math.min(70 * res.width, (W / 2 - r) / maxStep)
      if (i === 0) return { x: clampX(W / 2 + pan), y: up ? top + 12 : top + maxStep * dy }
      const step = Math.ceil(i / 2)
      const side = i % 2 === 1 ? -1 : 1
      const y = up ? top + 12 + step * dy : top + (maxStep - step) * dy
      return { x: clampX(W / 2 + side * step * dx + pan), y }
    }
    case 'wedge': {
      // 楔形：三角行（1,3,5,…），行内以行中心向两翼展开，宽 控制 翼展
      const rows = Math.max(1, Math.ceil((Math.sqrt(8 * count + 1) - 1) / 2))
      let row = 0
      let acc = 0
      for (let k = 0; k < rows; k++) {
        const inRow = 2 * k + 1
        if (i < acc + inRow) { row = k; break }
        acc += inRow
      }
      const col = i - acc
      const half = Math.min(W * 0.36, r + (W / 2 - r) * ((row + 1) / rows) * 0.5) * res.width
      const x = W / 2 + (col - row) * (half / Math.max(1, row))
      const y = res.base === 'wedge_up' ? top + (rows - 1 - row) * 64 : top + row * 64
      return { x: clampX(x + pan), y }
    }
    case 'cross': {
      // 交叉：两列相对角下行；tall 纵向拉开、wide 横向加宽
      const stepX = 26 * (res.base === 'cross_wide' ? 1.4 : 1)
      const stepY = res.base === 'cross_tall' ? 64 : 46
      const side = i % 2 === 0 ? -1 : 1
      const k = Math.floor(i / 2)
      const x = side < 0 ? r + 8 + k * stepX : W - r - 8 - k * stepX
      return { x: clampX(x + pan), y: top + k * stepY }
    }
    case 'ring': {
      // 环形：wide 半径放大；tall 椭圆拉高；flat 椭圆压扁
      let ringR = Math.min(W * 0.32, r * 2 + count * 14)
      const yScale = res.base === 'ring_tall' ? 0.85 : res.base === 'ring_flat' ? 0.35 : 0.55
      if (res.base === 'ring_wide') ringR *= 1.25
      const cx = W / 2
      const cy = top + ringR
      const angle = (Math.PI * 2 * i) / count - Math.PI / 2
      return { x: clampX(cx + ringR * Math.cos(angle) + pan), y: Math.max(top, cy + ringR * Math.sin(angle) * yScale) }
    }
    case 'grid': {
      // 双列网：奇偶列左/右，行下移 64（wide_wide 拉宽）
      const half = W * 0.16 * (res.base === 'grid_wide' ? 1.3 : 1)
      const x = i % 2 === 0 ? W / 2 - half : W / 2 + half
      return { x: clampX(x + pan), y: top + Math.floor(i / 2) * 64 }
    }
    case 'smile': {
      // 弧线：sin 弧上下（smile_up 反转）
      const s = Math.sin(Math.PI * t)
      const arc = res.base === 'smile_up' ? -1 : 1
      const x = r + (W - 2 * r) * t
      return { x: clampX(x + pan), y: top + arc * s * W * 0.05 }
    }
    case 'stream':
    default: {
      // 双列纵队（stream_dual / 层数 >1）：左右两列由 gap 同节奏鱼贯
      if (res.base === 'stream_dual' || res.layer > 1) {
        const x = i % 2 === 0 ? W * 0.3 : W * 0.7
        return { x: clampX(x + pan), y: top }
      }
      return { x: clampX(W / 2 + pan), y: top }
    }
  }
}