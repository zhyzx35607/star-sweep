const SINGLE_UNITS = [
  'K', 'M', 'B', 'T', 'P', 'E', 'Z', 'Y', 'R', 'Q',
  'A', 'C', 'D', 'F', 'G', 'H', 'I', 'J', 'L', 'N', 'O', 'S', 'U', 'V', 'W', 'X',
]

function extendedUnit(index: number): string {
  if (index < SINGLE_UNITS.length) return SINGLE_UNITS[index]
  let value = index - SINGLE_UNITS.length
  let unit = ''
  do {
    unit = String.fromCharCode(65 + (value % 26)) + unit
    value = Math.floor(value / 26) - 1
  } while (value >= 0)
  return unit.length === 1 ? `A${unit}` : unit
}

export function fmtNum(input: number): string {
  if (!Number.isFinite(input)) return '0'
  const n = Math.max(0, input)
  if (n < 100) return n.toFixed(1)
  if (n < 1000) return String(Math.round(n))

  let group = Math.max(1, Math.floor(Math.log10(n) / 3))
  let value = n / Math.pow(1000, group)
  let rounded = value >= 100 ? Math.round(value) : Number(value.toFixed(1))
  if (rounded >= 1000) {
    group += 1
    value = n / Math.pow(1000, group)
    rounded = value >= 100 ? Math.round(value) : Number(value.toFixed(1))
  }
  const display = value < 100 ? rounded.toFixed(1) : String(rounded)
  return `${display}${extendedUnit(group - 1)}`
}
