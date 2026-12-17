import * as THREE from "three"
import { box, mesh, print, barcode, finish } from "./commerce"

const { sin, cos, PI, abs, exp, max } = Math
const bell = (t: number) => exp(-t * t)
type Surface = (u: number, v: number) => [number, number, number, number?]

// Uniform parameter space keeps trim, topstitching and fasteners on the same drape.
function panel(
  group: THREE.Group,
  material: THREE.Material,
  cols: number,
  rows: number,
  surface: Surface,
  width: number,
  depth: number
) {
  const geo = new THREE.PlaneGeometry(1, 1, cols, rows)
  const position = geo.getAttribute("position")
  const uv = geo.getAttribute("uv")
  const colors = new Float32Array(position.count * 3)
  for (let i = 0; i < position.count; i++) {
    const u = uv.getX(i),
      v = 1 - uv.getY(i)
    const [x, y, z, shade = 1] = surface(u, v)
    position.setXYZ(i, x, y, z)
    uv.setXY(i, u * width, (1 - v) * depth)
    colors.fill(shade, i * 3, i * 3 + 3)
  }
  geo.setAttribute("color", new THREE.BufferAttribute(colors, 3))
  geo.computeVertexNormals()
  mesh(group, geo, material, 0, 0, 0)
}

function grain(twill: boolean) {
  let seed = 159
  const rand = () => (seed = (seed * 16807) % 2147483647) / 2147483647
  const texture = print(512, 512, (c) => {
    const pixels = c.createImageData(512, 512)
    for (let i = 0; i < 512 * 512; i++) {
      const x = i % 512,
        y = i >> 9
      const thread = twill
        ? 12 * cos((PI * (x + y)) / 4) + 7 * cos((PI * x) / 2)
        : 4 * sin((PI * y) / 8)
      const light = 218 + thread + (rand() - 0.5) * 58
      pixels.data.fill(light, i * 4, i * 4 + 3)
      pixels.data[i * 4 + 3] = 255
    }
    c.putImageData(pixels, 0, 0)
    if (!twill) {
      c.fillStyle = "rgba(97,61,24,.28)"
      for (let i = 0; i < 3400; i++)
        c.fillRect(rand() * 512, rand() * 512, 1 + rand() * 3, rand() + 0.5)
    }
  })
  texture.wrapS = texture.wrapT = THREE.RepeatWrapping
  return texture
}

function tissue(group: THREE.Group, side: number, material: THREE.Material) {
  const fold = new THREE.CatmullRomCurve3(
    [
      [1.25, -0.36],
      [1.53, 0.02],
      [1.64, 0.31],
      [1.74, 0.49],
      [1.85, 0.53],
      [1.96, 0.46],
      [2.13, 0.37],
      [2.32, 0.13],
    ].map(([x, y]) => new THREE.Vector3(x, y, 0))
  )
  panel(
    group,
    material,
    100,
    24,
    (u, v) => {
      const { x, y } = fold.getPoint(v)
      const t = u - 0.5,
        edge = v ** 3
      const crease = (offset: number, slope: number, scale: number) =>
        max(0, 1 - abs(t - offset + slope * (v - 0.66)) / scale)
      const wave =
        0.032 * sin(t * 17 + side * 3) +
        0.044 * sin(t * 6 + v * 4) +
        0.065 * crease(-0.327, 0.12 * side, 0.101) -
        0.043 * crease(-0.121, -0.065, 0.084) +
        0.078 * crease(0.086, 0.23 * side, 0.156) +
        0.032 * crease(0.281, -0.16, 0.063) +
        0.006 * sin(71 * t - 6 * v)
      return [
        side *
          (x + wave * 0.47 + edge * (0.105 * cos(t * 6) + side * t * 0.17)),
        y + wave * (0.72 + edge) + 0.027 * edge * sin(13 * t + side),
        t * 2.69 + edge * (0.14 * t - 0.032 * side),
        0.59 + 0.38 * v + 0.37 * wave,
      ]
    },
    2.69,
    1.4
  )
}

function jacket(shop: boolean) {
  const garment = new THREE.Group()
  const weave = grain(true)
  const fabric = new THREE.MeshStandardMaterial({
    color: 0x6b7247,
    map: weave,
    bumpMap: weave,
    bumpScale: 0.008,
    vertexColors: true,
    roughness: 0.91,
    side: THREE.DoubleSide,
  })
  const thread = finish(0xa7a077, 0.94)
  const horn = finish(0x473524, 0.38)
  const rim = finish(0x92724c, 0.38, 0.16)

  function stitch(
    surface: Surface,
    u0: number,
    v0: number,
    u1: number,
    v1: number
  ) {
    const pts = Array.from({ length: 40 }, (_, i) => {
      const f = i / 39
      const [x, y, z] = surface(u0 + (u1 - u0) * f, v0 + (v1 - v0) * f)
      return new THREE.Vector3(x, y + 0.004, z)
    })
    const line = new THREE.CatmullRomCurve3(pts)
    const count = Math.ceil(line.getLength() / 0.035)
    const seams = new THREE.InstancedMesh(
      new THREE.CylinderGeometry(0.004, 0.004, 1, 5),
      thread,
      count
    )
    const up = new THREE.Vector3(0, 1, 0),
      offset = new THREE.Object3D()
    for (let i = 0; i < count; i++) {
      const a = line.getPointAt(i / count),
        b = line.getPointAt((i + 0.72) / count)
      offset.position.lerpVectors(a, b, 0.5)
      offset.scale.y = a.distanceTo(b)
      offset.quaternion.setFromUnitVectors(up, b.sub(a).normalize())
      offset.updateMatrix()
      seams.setMatrixAt(i, offset.matrix)
    }
    garment.add(seams)
  }

  function button(surface: Surface, u: number, v: number) {
    const [x, y, z] = surface(u, v)
    const mount = new THREE.Group()
    mount.position.set(x, y + 0.013, z)
    mount.rotation.x = -Math.atan2(
      surface(u, v + 0.01)[1] - surface(u, v - 0.01)[1],
      surface(u, v + 0.01)[2] - surface(u, v - 0.01)[2]
    )
    garment.add(mount)
    mesh(
      mount,
      new THREE.CylinderGeometry(0.061, 0.058, 0.026, 32),
      horn,
      0,
      0,
      0
    )
    mesh(
      mount,
      new THREE.TorusGeometry(0.051, 0.008, 8, 32),
      rim,
      0,
      0.013,
      0
    ).rotation.x = PI / 2
    for (const dx of [-0.01, 0.01])
      mesh(
        mount,
        new THREE.CylinderGeometry(0.005, 0.005, 0.039, 6),
        thread,
        dx,
        0.016,
        0
      ).rotation.x = PI / 2
  }

  // Bias folds radiate from each armhole. Depress the neck and button line.
  function height(x: number, z: number) {
    const a = abs(x),
      b = z + 0.1 * x
    const shoulder = b + 0.77 - 0.36 * a
    // Tension creases taper out from the armholes and the bottom fold.
    const crease = (d: number) =>
      0.022 * bell((d + 0.056) / 0.06) - 0.039 * bell(d / 0.036)
    return (
      crease(shoulder + 0.126 + 0.065 * sin(x * 6)) * bell((a - 1.04) / 0.36) +
      crease(z - 0.4 * a - 0.31 - 0.07 * sin(x * 4)) * bell((a - 1.23) / 0.32) +
      crease(z + 0.12 * x - 1.04) * bell((x + 0.51) / 0.54) +
      0.043 +
      0.027 * cos(5 * x + 2 * z) +
      0.017 * sin(8 * z - 3 * x) +
      0.013 * sin(15 * x + 4 * z) +
      0.029 *
        sin(17 * shoulder) *
        bell(shoulder / 0.35) *
        bell((a - 1.08) / 0.49) +
      0.022 * sin(17 * (z + 0.37 * a) + x) * bell((a - 1.38) / 0.19) +
      0.012 * sin(23 * (z - 0.15 * x)) * bell((z - 0.96) / 0.28) -
      0.095 * bell((a - 1.51) / 0.14) -
      0.074 * bell((z - 1.29) / 0.09) -
      0.145 * bell(x / 0.39) * bell((z + 0.83) / 0.37) -
      0.023 * bell(x / 0.185)
    )
  }

  let lowerFold: Surface | undefined
  let frontHem: Surface | undefined
  for (const layer of [1, 0]) {
    const front: Surface = (u, v) => {
      const a = 2 * u - 1,
        b = 2 * v - 1
      const x =
        a *
        (1.49 -
          0.035 * layer -
          0.074 * b ** 8 +
          0.017 * sin(9 * b + layer) +
          0.013 * sin(6 * b))
      const z =
        b * (1.263 - 0.071 * a ** 8) +
        0.172 * a * a * (1 - v) ** 4 +
        0.015 * cos(6 * x + layer)
      const top = height(x, z) - 0.09 * (a ** 28 + b ** 24)
      const y = shop && layer ? top * 0.46 - 0.168 : top - 0.207 * layer
      const nearPocket = max(
        abs(abs(x) - 0.757) - 0.401,
        abs(z - 0.373) - 0.438,
        0
      )
      const neck = Math.hypot(x / 0.68, (z + 0.81) / 0.66)
      const shade =
        0.99 -
        0.36 * layer -
        0.46 * bell(nearPocket / 0.049) -
        0.42 * bell(x / 0.161) -
        0.79 * bell(neck ** 2) -
        0.27 * (a ** 14 + b ** 16)
      return [x, y, z, max(0.09, shade)]
    }
    panel(garment, fabric, 120, 100, front, 2.97, 2.55)
    // Once lifted, the lower return and its rolled hems are visible from below.
    const underside: Surface = (u, v) => {
      const [x, , z] = front(u, v)
      return [
        x * 0.975,
        -0.334 + 0.013 * cos(6 * x - 2 * z) + 0.009 * sin(12 * z + x),
        z * 0.973,
        0.52,
      ]
    }
    const back = lowerFold ?? underside
    if (shop && layer) panel(garment, fabric, 60, 50, underside, 2.91, 2.5)
    for (const side of [0, 1]) {
      for (const hem of [false, true]) {
        const roll: Surface = (u, v) => {
          const a = hem ? u : side,
            b = hem ? side : u
          const [x, y, z] = front(a, b)
          const [bx, by, bz] = shop
            ? back(a, b)
            : [x, y - (hem ? 0.235 : 0.237), z]
          const round =
            (side ? 1 : -1) *
            (hem ? 0.034 : 0.03) *
            sin(PI * v) *
            (shop ? 1 - (2 * u - 1) ** 12 : 1)
          return [
            x + (bx - x) * v + (hem ? 0 : round),
            y + (by - y) * v,
            z + (bz - z) * v + (hem ? round : 0),
            hem ? 0.55 - 0.4 * v : 0.5 - 0.38 * v,
          ]
        }
        if (shop && hem && side && !layer) frontHem = roll
        panel(
          garment,
          fabric,
          hem ? 120 : 100,
          hem ? 9 : 8,
          roll,
          hem ? 2.97 : 2.55,
          0.24
        )
      }
    }
    lowerFold = front
  }

  const placket: Surface = (u, v) => {
    const z = -0.49 + 1.734 * v
    const x = 0.24 * (u - 0.5) + 0.011 * sin(8 * z)
    return [
      x,
      height(x, z) + 0.021 + 0.029 * sin(PI * u) ** 0.35 - 0.049 * v ** 32,
      z,
      0.97 - 0.27 * cos(2 * PI * u) ** 11,
    ]
  }
  panel(garment, fabric, 16, 84, placket, 0.24, 1.73)
  for (const u of [0.1, 0.9]) stitch(placket, u, 0, u, 1)
  for (const v of [0.088, 0.346, 0.605, 0.864]) button(placket, 0.5, v)
  if (frontHem) {
    const hem = frontHem
    const turn: Surface = (u, v) => {
      const [x, y, z, shade = 1] = placket(u, 1)
      const [bx, by, bz] = hem(0.5 + x / 2.84, v)
      return [
        x + (bx - x) * v,
        y + (by - y) * v,
        z + (bz - z) * v + 0.048 * sin(PI * v),
        shade * (1 - 0.8 * v),
      ]
    }
    panel(garment, fabric, 16, 12, turn, 0.24, 0.23)
    for (const u of [0.1, 0.9]) stitch(turn, u, 0, u, 1)
  }

  for (const side of [-1, 1]) {
    const center = side * 0.757
    for (const flap of [false, true]) {
      const pocket: Surface = (u, v) => {
        const a = 2 * u - 1
        const x = center + a * (flap ? 0.423 : 0.399)
        const z = flap
          ? -0.096 + v * (0.367 - 0.111 * abs(a))
          : -0.051 + v * (0.865 - 0.091 * a ** 8)
        const edge = a ** 14 + (2 * v - 1) ** 16
        const y =
          height(x, z) +
          (flap ? 0.101 : 0.049) -
          0.026 * edge +
          0.005 * sin(13 * u + v * 3) +
          0.009 * sin(PI * v) * cos(5 * u)
        return [
          x,
          y,
          z,
          (flap ? 1.07 : 0.93) -
            0.24 * edge -
            (flap ? 0 : 0.48 * bell((z - 0.128) / 0.164)),
        ]
      }
      panel(
        garment,
        fabric,
        40,
        flap ? 16 : 40,
        pocket,
        0.82,
        flap ? 0.36 : 0.86
      )
      if (flap) {
        panel(
          garment,
          fabric,
          40,
          3,
          (u, v) => {
            const [x, y, z] = pocket(u, 1)
            return [x, y - 0.032 * v, z, 0.68 - 0.49 * v]
          },
          0.82,
          0.032
        )
      }
      for (const u of [0.036, 0.964]) stitch(pocket, u, 0.035, u, 0.946)
      stitch(pocket, 0.036, 0.946, 0.964, 0.946)
      if (flap) {
        stitch(pocket, 0.036, 0.088, 0.964, 0.088)
        button(pocket, 0.5, 0.645)
      }
    }
  }

  const band: Surface = (u, v) => {
    const angle = (2 * u - 1) * 2.983
    return [
      (0.476 - 0.027 * v) * sin(angle),
      -0.196 + 0.527 * v + 0.045 * cos(angle),
      -0.805 - (0.359 + 0.041 * v) * cos(angle),
      0.23 + 0.57 * v,
    ]
  }
  panel(garment, fabric, 80, 12, band, 2.74, 0.38)
  const tag = print(320, 124, (c) => {
    c.fillStyle = "#e2d9bd"
    c.fillRect(0, 0, 320, 124)
    c.fillStyle = "#383524"
    c.textAlign = "center"
    c.font = "bold 56px Arial"
    c.fillText("S A Y L A", 160, 66)
    c.font = "bold 28px Arial"
    c.fillText("M", 160, 105)
  })
  panel(
    garment,
    new THREE.MeshStandardMaterial({ map: tag, side: THREE.DoubleSide }),
    24,
    4,
    (u, v) => {
      const [x, y, z] = band(0.5 + 0.133 * (u - 0.5), 0.757 - 0.256 * v)
      return [x, y, z + 0.006]
    },
    1,
    1
  )
  for (const side of [-1, 1]) {
    const lapel: Surface = (u, v) => {
      const [x, y, z] = band(0.5 + side * u * 0.5, 1)
      const angle = u * 2.983
      const point = u ** 4
      const dx = 0.235 * sin(angle) + 0.375 * point
      const dz = -0.12 * cos(angle) + 0.26 * point
      return [
        x + side * v * dx,
        y + sin(PI * v) * 0.057 - v * (0.248 - 0.098 * point),
        z + dz * v,
        1.03 - 0.19 * v ** 18 - 0.1 * sin(PI * u),
      ]
    }
    panel(garment, fabric, 70, 16, lapel, 1.6, 0.37)
    stitch(lapel, 0, 0.9, 0.984, 0.9)
    stitch(lapel, 0.984, 0.04, 0.984, 0.9)
    for (const tip of [false, true]) {
      panel(
        garment,
        fabric,
        50,
        3,
        (u, v) => {
          const [x, y, z] = tip ? lapel(1, u) : lapel(u, 1)
          return [x, y - 0.023 * v, z, 0.72 - 0.43 * v]
        },
        tip ? 0.42 : 1.6,
        0.023
      )
    }
  }
  garment.rotation.x = 0.13
  garment.position.y = 0.515
  return garment
}

function packedBox(shop: boolean): THREE.Group {
  const group = new THREE.Group()
  const kraft = finish(0xc59563, 0.86)
  kraft.map = grain(false)
  kraft.bumpMap = kraft.map
  kraft.bumpScale = 0.006
  const edge = finish(0xaf8058, 0.9)
  const lining = finish(0xe5def2, 0.96)
  const paper = lining.clone()
  paper.side = THREE.DoubleSide
  paper.vertexColors = true
  paper.bumpMap = kraft.map
  paper.bumpScale = 0.004

  box(group, edge, 3.76, 0.09, 3.04, 0.033, 0, -0.771, 0)
  for (const side of [-1, 1]) {
    box(group, kraft, 0.1, 1.08, 2.87, 0.022, side * 1.83, -0.195, 0)
    box(group, kraft, 3.76, 1.08, 0.09, 0.018, 0, -0.195, side * 1.477)
    box(group, edge, 0.095, 0.039, 2.83, 0.013, side * 1.834, 0.348, 0)
    tissue(group, side, paper)
  }
  // Rear flap stays raised. The front flap folds down against the mailer.
  const tilt = 0.57
  box(
    group,
    kraft,
    3.74,
    0.075,
    1.48,
    0.027,
    0,
    0.337 + 0.74 * Math.sin(tilt),
    -1.476 - 0.74 * Math.cos(tilt)
  ).rotation.x = tilt
  box(group, edge, 3.72, 0.071, 0.095, 0.03, 0, 0.324, -1.479)
  if (shop) {
    // Low, creased sheet follows the slope of the folded garment.
    panel(
      group,
      lining.copy(paper),
      80,
      64,
      (u, v) => {
        const x = (u - 0.5) * 3.56,
          z = (v - 0.5) * 2.864
        const ridge =
          0.026 * abs(sin(7 * x + 3 * z)) + 0.015 * abs(sin(12 * z - 2 * x))
        const edge = (2 * u - 1) ** 8 + (2 * v - 1) ** 10
        return [
          x,
          0.117 - 0.129 * z + ridge + 0.039 * edge,
          z,
          0.73 - 0.21 * edge + ridge,
        ]
      },
      3.56,
      2.864
    )
  } else {
    box(group, lining, 3.5, 0.88, 2.79, 0.17, 0, -0.26, 0)
  }
  panel(
    group,
    paper,
    100,
    12,
    (u, v) => {
      const x = (u - 0.5) * 3.41
      return [
        x,
        0.149 +
          0.195 * sin(v * PI) +
          0.027 * sin(5 * x + v * 3) +
          0.011 * sin(21 * x - v * 2),
        (shop ? 1.26 + 0.147 * v : 1.055 + 0.352 * v) +
          0.02 * sin(5 * x + v * 2),
        0.59 + 0.32 * sin(PI * v),
      ]
    },
    3.41,
    0.36
  )
  const garment = jacket(shop)
  group.add(garment)
  box(group, kraft, 3.73, 1.015, 0.067, 0.024, 0, -0.164, 1.594).rotation.x =
    -0.07
  box(group, kraft, 3.73, 0.075, 0.17, 0.033, 0, 0.331, 1.504)
  const label = print(640, 320, (c) => {
    c.fillStyle = "#fcf7ee"
    c.fillRect(0, 0, 640, 320)
    c.fillStyle = "#292630"
    c.font = "bold 48px Arial"
    c.fillText("Order 1042", 26, 62)
    c.font = "bold 28px monospace"
    c.fillText("1 / 1", 492, 58)
    c.fillRect(24, 82, 592, 6)
    c.strokeStyle = "#292630"
    c.lineWidth = 4
    c.strokeRect(460, 108, 152, 183)
    c.fillRect(460, 108, 152, 49)
    c.font = "bold 105px Arial"
    c.fillText("01", 478, 262)
    c.fillStyle = "#fcf7ee"
    c.font = "bold 29px Arial"
    c.fillText("PARCEL", 476, 143)
    c.save()
    c.scale(1.22, 1)
    barcode(c, 22, 110, 139)
    c.restore()
    c.fillStyle = "#292630"
    c.font = "26px monospace"
    c.fillText("SL   0000 1042   01   M", 26, 285)
  })
  mesh(
    group,
    new THREE.PlaneGeometry(1.15, 0.575),
    new THREE.MeshStandardMaterial({ map: label }),
    0.77,
    -0.166,
    1.632
  ).rotation.x = -0.07
  if (shop) {
    group.traverse((part) => {
      if (part instanceof THREE.Mesh)
        part.castShadow = part.receiveShadow = true
    })
    const packedY = garment.position.y,
      packedPitch = garment.rotation.x
    group.userData.pose = (progress: number) => {
      const t = THREE.MathUtils.clamp(progress, 0, 1)
      garment.position.y = packedY + 0.6 * t
      garment.rotation.x = packedPitch + 0.2 * t
      lining.color.copy(paper.color).multiplyScalar(0.58 + 0.42 * t)
    }
    group.userData.pose(0)
  }
  return group
}

export function parcel(): THREE.Group {
  return packedBox(false)
}

export function shopParcel(): THREE.Group {
  return packedBox(true)
}
