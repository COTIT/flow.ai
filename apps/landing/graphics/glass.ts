import * as T from "three"
import { RoundedBoxGeometry } from "three/addons/geometries/RoundedBoxGeometry.js"

// Coordinates are proportions derived from the Olivet concept artwork, not production measurements.
export function glass() {
  const model = new T.Group()
  const finish = (
    color: number,
    metalness: number,
    roughness: number,
    coat = 0
  ) =>
    new T.MeshPhysicalMaterial({
      color,
      metalness,
      roughness,
      clearcoat: coat,
      clearcoatRoughness: 0.13,
    })
  const olive = finish(0x45421c, 0.26, 0.2, 0.98)
  const dark = finish(0x171817, 0.12, 0.43, 0.24)
  const gold = finish(0xc4b58d, 0.9, 0.22)
  const black = finish(0x121016, 0.22, 0.19, 1)
  const iris = finish(0x261e46, 0.45, 0.13, 1)
  const orange = finish(0xff4a03, 0.07, 0.36, 0.18)
  const pad = finish(0x9f925a, 0.18, 0.23, 0.8)
  const led = new T.MeshBasicMaterial({ color: 0xbdf7bf })
  // Edge tint and two softbox reflections move with the curved lens.
  const glass = new T.ShaderMaterial({
    side: T.DoubleSide,
    transparent: true,
    depthWrite: false,
    vertexShader: `
    varying vec3 vPos;
    varying vec3 vNormal;
    varying float high;
    void main() {
      vec4 mv=modelViewMatrix*vec4(position,1.);
      vPos=mv.xyz;
      vNormal=normalMatrix*normal;
      high=position.y/43.+.5;
      gl_Position=projectionMatrix*mv;
    }`,
    fragmentShader: `
    varying vec3 vPos;
    varying vec3 vNormal;
    varying float high;
    void main(){
     vec3 viewDir=normalize(-vPos);
     vec3 n=normalize(vNormal);
     vec3 r=reflect(-viewDir,n);
     float fresnel=pow(1.0-abs(dot(viewDir,n)),2.4);
     float spot=r.x*.87-r.y*.42;
     float band=smoothstep(.73,.756,spot)*(1.-smoothstep(.82,.95,spot));
     float rim=1.-smoothstep(0.,.025,abs(spot-.69));
     float glow=pow(max(0.,r.y*.89+r.x*.36+r.z*.27),12.);
     vec3 tint=mix(vec3(.65,.77,.78),vec3(.27,.25,.38),smoothstep(.24,1.,high));
     vec3 rgb=mix(tint,vec3(.97,.98,1.),band*.95+rim*.52+glow*.45);
     gl_FragColor=vec4(rgb,.12+.25*high*high+fresnel*.45+band*.17+rim*.11);
    }`,
  })
  function add(
    group: T.Group,
    geo: T.BufferGeometry,
    mat: T.Material,
    x = 0,
    y = 0,
    z = 0
  ) {
    const m = new T.Mesh(geo, mat)
    m.position.set(x, y, z)
    group.add(m)
    return m
  }
  function box(
    g: T.Group,
    x: number,
    y: number,
    z: number,
    w: number,
    h: number,
    d: number,
    r: number,
    mat: T.Material
  ) {
    return add(g, new RoundedBoxGeometry(w, h, d, 4, r), mat, x, y, z)
  }
  function extrude(shape: T.Shape, depth: number, bevel: number) {
    const geo = new T.ExtrudeGeometry(shape, {
      depth,
      bevelEnabled: true,
      bevelSegments: 5,
      bevelThickness: bevel,
      bevelSize: bevel,
      curveSegments: 24,
    })
    return geo.translate(0, 0, -depth / 2)
  }
  const inner = new T.Shape()
  inner.moveTo(12, 7)
  inner.bezierCurveTo(12.9, 17, 22, 20.65, 37, 20.75)
  inner.bezierCurveTo(50, 21, 60.8, 19.7, 62.1, 11.5)
  inner.bezierCurveTo(63.1, 5, 61, -10.3, 57.6, -14.7)
  inner.bezierCurveTo(54.4, -19.1, 49.1, -20.4, 40, -20.3)
  inner.bezierCurveTo(27.5, -20.2, 20.8, -18.1, 16.6, -10.1)
  inner.bezierCurveTo(14, -5.1, 11.6, 2.6, 12, 7)
  const outer = new T.Shape()
  outer.moveTo(8.6, 8.2)
  outer.bezierCurveTo(9.5, 20.8, 21.9, 24.1, 36.3, 24.2)
  outer.bezierCurveTo(47.5, 24.6, 59, 23, 70.6, 21)
  outer.quadraticCurveTo(72.2, 20.8, 72.1, 19.3)
  outer.lineTo(71.4, 11.2)
  outer.bezierCurveTo(71.1, 9.5, 67.6, 9.6, 66.1, 4.8)
  outer.bezierCurveTo(64.9, -2.1, 64.2, -11.8, 60.2, -16.5)
  outer.bezierCurveTo(56.4, -21.4, 50.5, -23, 40.1, -22.9)
  outer.bezierCurveTo(26.1, -22.9, 18.6, -20.3, 14.1, -11.4)
  outer.bezierCurveTo(11.6, -6.5, 8.1, 2.6, 8.6, 8.2)
  outer.holes.push(inner)
  const rim = extrude(outer, 3.6, 0.75)
  const lens = new T.ShapeGeometry(inner, 32)
  function bend(geo: T.BufferGeometry, curve: number) {
    const p = geo.getAttribute("position")
    for (let i = 0; i < p.count; i++) {
      const x = p.getX(i),
        y = p.getY(i)
      p.setZ(
        i,
        p.getZ(i) -
          x * x * 0.00117 +
          curve * (1 - ((x - 37) ** 2 + y * y) / 750)
      )
    }
    geo.computeVertexNormals()
  }
  bend(rim, 0)
  bend(lens, 1.65)
  const bridge = new T.Shape()
  bridge.moveTo(-12, 14.1)
  bridge.bezierCurveTo(-7.6, 10.4, 7.6, 10.4, 12, 14.1)
  bridge.lineTo(11, 3.8)
  bridge.bezierCurveTo(6, 7.5, -6, 7.5, -11, 3.8)
  bridge.closePath()
  add(model, extrude(bridge, 3.5, 1), olive, 0, 0, -0.15)
  // A variable section keeps the temple broad at the electronics and thin at the ear.
  function temple(stations: [number, number, number, number, number][]) {
    const pos: number[] = [],
      idx: number[] = [],
      n = 24
    const cross = (a: number) => Math.sign(a) * Math.pow(Math.abs(a), 0.65)
    for (const [k, [dist, x, y, w, h]] of stations.entries()) {
      for (let j = 0; j < n; j++) {
        const a = (j / n) * Math.PI * 2
        pos.push(x + w * cross(Math.cos(a)), y + h * cross(Math.sin(a)), -dist)
        if (k) {
          const a = (k - 1) * n + j,
            b = (k - 1) * n + ((j + 1) % n)
          idx.push(a, a + n, b, b, a + n, b + n)
        }
      }
    }
    const g = new T.BufferGeometry()
    g.setAttribute("position", new T.Float32BufferAttribute(pos, 3))
    g.setIndex(idx)
    g.computeVertexNormals()
    return g
  }
  const arm = temple([
    [9, 69, 15.9, 2.8, 4.6],
    [12, 69, 15.9, 3, 4.9],
    [18, 69.1, 15.95, 3.05, 5],
    [40, 69.35, 16.05, 3.15, 5],
    [55, 69.3, 16.2, 3.05, 4.9],
    [69, 69.1, 16.2, 2.85, 4.45],
    [79, 68.8, 16, 2.55, 3.85],
    [85, 68.55, 15.75, 2.38, 3.48],
    [90, 68.3, 15.34, 2.2, 3.16],
  ])
  const ear = temple([
    [89.9, 68.3, 15.34, 2.2, 3.16],
    [95, 67.6, 14.7, 2.14, 3.12],
    [100, 66.8, 13.5, 2.02, 3.25],
    [105, 65.8, 11.3, 1.93, 3.52],
    [110, 64.6, 8.1, 1.88, 3.7],
    [120, 62, 0, 1.98, 4.25],
    [128, 60, -6.9, 2.05, 4.45],
    [132, 59, -9.4, 2, 4.3],
    [134, 58.4, -10.2, 1.8, 3.97],
    [136, 58, -10.8, 1.4, 3.25],
    [137.4, 57.8, -11.2, 1, 2],
    [138, 57.5, -11.4, 0.1, 0.1],
  ])
  const petal = new T.Shape()
  petal.moveTo(0.1, 0.1)
  petal.bezierCurveTo(1, 0.12, 1.75, 1, 1.5, 1.55)
  petal.bezierCurveTo(0.87, 1.66, 0.12, 1, 0.1, 0.1)
  const mark = new T.ShapeGeometry(petal, 9)
  for (const sign of [-1, 1]) {
    const g = new T.Group()
    g.scale.x = sign
    model.add(g)
    add(g, rim, olive)
    add(g, lens, glass)
    const nose = add(g, new T.SphereGeometry(1, 24, 20), pad, 12, 0, -4.45)
    nose.scale.set(1.9, 7.7, 3.2)
    nose.rotation.z = 0.27
    add(g, arm, dark)
    add(g, ear, olive)
    box(g, 68.9, 15.9, -8.2, 6.4, 9.95, 7.6, 1.3, olive)
    box(g, 69, 15.9, -13.1, 6.12, 9.6, 4.9, 0.65, gold)
    box(g, 71.95, 15.9, -10.7, 0.8, 4.5, 4.3, 0.35, gold)
    // Concept microphone port and recessed speaker grille on the outer temple.
    const hole = (
      x: number,
      y: number,
      z: number,
      r: number,
      material: T.Material
    ) => {
      const part = add(
        g,
        new T.CylinderGeometry(r, r, 0.12, 32),
        material,
        x,
        y,
        z
      )
      part.rotation.z = Math.PI / 2
    }
    hole(72.51, 16, -44, 1.03, gold)
    hole(72.62, 16, -44, 0.84, black)
    hole(72.72, 16, -44, 0.57, dark)
    const grille = box(g, 71.96, 16, -73.5, 0.52, 5.45, 15.4, 0.25, dark)
    grille.rotation.y = 0.055
    for (let row = -1; row <= 1; row++)
      for (let col = -5; col <= 5; col++) {
        const z = -73.5 + col * 1.21 + (row === 0 ? 0.55 : 0)
        const x = 72.27 + (z + 73.5) * 0.055
        hole(x, 16 + row * 1.25, z, 0.44, black)
      }
    const tag = new T.Shape()
    tag.moveTo(-5, 2.46)
    tag.lineTo(5, 2.46)
    tag.bezierCurveTo(8.3, 2.46, 8.3, -2.46, 5, -2.46)
    tag.lineTo(-5, -2.46)
    tag.bezierCurveTo(-8.3, -2.46, -8.3, 2.46, -5, 2.46)
    add(g, extrude(tag, 0.55, 0.18), orange, 72.26, 16, -29.5).rotation.y =
      Math.PI / 2
    for (const sx of [-1, 1])
      for (const sy of [-1, 1]) {
        const glyph = add(g, mark, dark, 72.76, 16, -29.5)
        glyph.rotation.y = Math.PI / 2
        glyph.scale.set(sx * 1.27, sy * 1.27, 1)
      }
    for (const [z, r, mat] of [
      [-2.4, 3.15, gold],
      [-2.02, 2.73, black],
      [-1.82, 1.72, iris],
      [-1.72, 0.88, black],
    ] as const) {
      const part = add(
        g,
        new T.CylinderGeometry(r, r, 0.55, 48),
        mat,
        67.45,
        16.25,
        z
      )
      part.rotation.x = Math.PI / 2
    }
    add(g, new T.SphereGeometry(0.37, 12, 10), gold, 66.72, 17.18, -1.52)
    if (sign < 0) add(g, new T.SphereGeometry(0.49, 12, 10), led, 61, 20, -1.93)
  }
  // A transparent lens overlay, anchored to the same frame as the physical details.
  const panel = document.createElement("canvas")
  panel.width = 720
  panel.height = 360
  const ctx = panel.getContext("2d")!
  ctx.fillStyle = "rgba(28,31,34,.88)"
  ctx.beginPath()
  ctx.roundRect(12, 12, 696, 336, 58)
  ctx.fill()
  ctx.strokeStyle = "#ffffff"
  ctx.lineWidth = 5
  ctx.stroke()
  ctx.fillStyle = "#d2ffa7"
  for (const [i, h] of [35, 76, 122, 80, 110, 69, 34].entries()) {
    ctx.beginPath()
    ctx.roundRect(78 + i * 22, 155 - h / 2, 12, h, 6)
    ctx.fill()
  }
  ctx.font = "570 128px Inter, sans-serif"
  ctx.fillStyle = "#fff"
  ctx.fillText("1 × M", 281, 203)
  ctx.fillStyle = "#a899e4"
  ctx.beginPath()
  ctx.roundRect(78, 260, 564, 10, 5)
  ctx.fill()
  const map = new T.CanvasTexture(panel)
  map.colorSpace = T.SRGBColorSpace
  const hud = add(
    model,
    new T.PlaneGeometry(36, 18),
    new T.MeshBasicMaterial({
      map,
      transparent: true,
      toneMapped: false,
      depthWrite: false,
    }),
    37,
    1,
    2
  )
  hud.rotation.y = 0.095
  hud.renderOrder = 3
  hud.name = "lens-draft"
  hud.visible = false
  return model
}
