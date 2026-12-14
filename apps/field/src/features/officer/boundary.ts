export type Point = [number, number]
const metres = 6371008.8 * Math.PI / 180

export function coordinates(lat: string, lon: string): Point | null {
  const pair = [lat, lon].map(s => s.trim().replace(',', '.'))
  if (!pair.every(s => /^[+-]?(?:\d+\.?\d*|\.\d+)$/.test(s))) return null
  const [y, x] = pair.map(Number)
  return Math.abs(y) <= 90 && Math.abs(x) <= 180 ? [y, x] : null
}

function project([lat, lon]: Point, [y, x]: Point): Point {
  return [(lon - x) * metres * Math.cos(y * Math.PI / 180), (lat - y) * metres]
}

// A warning, never a geofence. The rectangle is deliberately approximate.
export function checkPosition(point: Point, village?: Point) {
  const [lat, lon] = point
  return lat > -0.9 || lat < -11.8 || lon < 29.2 || lon > 40.6 ||
    (!!village && Math.hypot(...project(point, village)) > 50000)
}

export function measure(points: Point[]) {
  const xy = points.map(point => project(point, points[0]))
  const cross = ([a,b]: Point, [c,d]: Point, [e,f]: Point) => (c-a)*(f-b)-(d-b)*(e-a)
  const n = xy.length
  let area = 0
  for (let i = 0; i < n; i++) {
    const a = xy[i], b = xy[(i+1) % n]
    if (Math.hypot(a[0]-b[0], a[1]-b[1]) < 0.1) return { xy, ha: 0 }
    area += cross([0,0], a, b)
    for (let j = i+2; j < n; j++) {
      if (i === 0 && j === n-1) continue
      const c = xy[j], d = xy[(j+1) % n]
      if ([0,1].some(k => Math.max(a[k],b[k]) < Math.min(c[k],d[k]) || Math.max(c[k],d[k]) < Math.min(a[k],b[k]))) continue
      if (cross(a,b,c)*cross(a,b,d) <= 0 && cross(c,d,a)*cross(c,d,b) <= 0) return { xy, ha: 0 }
    }
  }
  return { xy, ha: Math.round(Math.abs(area)/2)/10000 }
}
