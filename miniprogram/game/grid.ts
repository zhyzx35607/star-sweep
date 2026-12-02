// 病毒空间网格：均匀格子哈希（cell=128），把投射物命中/玩家碰撞/AI 威胁感知的
// 近邻查询从全表扫描压到邻格枚举。从 world.ts 拆出（纯结构重构，无行为变化）。
import { Virus } from './worldTypes'

export class VirusGrid {
  private readonly grid = new Map<string, Virus[]>()
  private readonly cell = 128

  rebuild(viruses: Virus[]): void {
    this.grid.clear()
    for (const v of viruses) {
      if (v.dead) continue
      const minX = Math.floor((v.x - v.r) / this.cell)
      const maxX = Math.floor((v.x + v.r) / this.cell)
      const minY = Math.floor((v.y - v.r) / this.cell)
      const maxY = Math.floor((v.y + v.r) / this.cell)
      for (let gx = minX; gx <= maxX; gx++) {
        for (let gy = minY; gy <= maxY; gy++) {
          const key = `${gx},${gy}`
          const bucket = this.grid.get(key)
          if (bucket) bucket.push(v)
          else this.grid.set(key, [v])
        }
      }
    }
  }

  query(x: number, y: number, radius: number): Virus[] {
    const minX = Math.floor((x - radius) / this.cell)
    const maxX = Math.floor((x + radius) / this.cell)
    const minY = Math.floor((y - radius) / this.cell)
    const maxY = Math.floor((y + radius) / this.cell)
    const seen = new Set<number>()
    const result: Virus[] = []
    for (let gx = minX; gx <= maxX; gx++) {
      for (let gy = minY; gy <= maxY; gy++) {
        const bucket = this.grid.get(`${gx},${gy}`)
        if (!bucket) continue
        for (const v of bucket) {
          if (v.dead || seen.has(v.id)) continue
          seen.add(v.id)
          result.push(v)
        }
      }
    }
    return result
  }
}
