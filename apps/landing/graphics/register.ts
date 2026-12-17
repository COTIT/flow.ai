import * as THREE from "three"
import type { Lang } from "../lib/site"
import { barcode, box, finish, mesh, print } from "./commerce"

function display(lang: Lang, paid: boolean) {
  const t = (en: string, nl: string, sw: string) => ({ en, nl, sw })[lang]
  const euros = new Intl.NumberFormat(lang, {
    style: "currency",
    currency: "EUR",
  })
  const total = euros.format(107)
  return print(1540, 1000, (c) => {
    const ink = "#15171e"
    function panel(
      x: number,
      y: number,
      w: number,
      h: number,
      r: number,
      color: string
    ) {
      c.fillStyle = color
      c.beginPath()
      c.roundRect(x, y, w, h, r)
      c.fill()
    }
    function label(
      text: string,
      x: number,
      y: number,
      size: number,
      color = ink,
      align: CanvasTextAlign = "left",
      maxWidth?: number
    ) {
      c.textAlign = align
      c.fillStyle = color
      c.font = `600 ${size}px Inter, -apple-system, Arial, sans-serif`
      c.fillText(text, x, y, maxWidth)
    }
    c.beginPath()
    c.roundRect(0, 0, 1540, 1000, 56)
    c.clip()
    c.fillStyle = "#090b11"
    c.fillRect(0, 0, 1540, 1000)
    c.save()
    c.translate(50, 50)
    c.beginPath()
    c.roundRect(0, 0, 1440, 900, 32)
    c.clip()
    c.fillStyle = "#f0eff5"
    c.fillRect(0, 0, 1440, 900)
    if (paid) {
      label("Sayla Till", 720, 122, 48, "#504e61", "center")
      panel(595, 194, 250, 250, 125, "#30275e")
      c.strokeStyle = "#fff"
      c.lineWidth = 24
      c.lineCap = "round"
      c.lineJoin = "round"
      c.beginPath()
      c.moveTo(657, 316)
      c.lineTo(702, 361)
      c.lineTo(788, 271)
      c.stroke()
      label(
        t("Payment received", "Betaling ontvangen", "Malipo yamepokelewa"),
        720,
        578,
        79,
        ink,
        "center",
        1330
      )
      label(total, 720, 758, 144, ink, "center")
    } else {
      panel(904, 0, 536, 900, 0, "#e8e7f0")
      label(t("Current sale", "Huidige verkoop", "Mauzo ya sasa"), 64, 104, 58)
      label(
        t("2 items", "2 artikelen", "Bidhaa 2"),
        840,
        102,
        33,
        "#504e61",
        "right"
      )
      panel(64, 164, 776, 3, 1, "#dddce4")
      for (const [i, name] of [
        t("Olive jacket", "Olijfgroen jasje", "Koti la kijani"),
        t("Canvas tote", "Canvas tas", "Mfuko wa turubai"),
      ].entries()) {
        const y = 220 + 222 * i
        panel(64, y, 164, 164, 24, i ? "#f0e9df" : "#e7ebdf")
        c.save()
        c.translate(146, y + 82)
        if (!i) {
          const olive = c.createLinearGradient(-63, 0, 63, 0)
          for (const [at, color] of [
            "#525a36",
            "#828953",
            "#565c36",
            "#858962",
            "#535938",
          ].entries())
            olive.addColorStop(at / 4, color)
          c.fillStyle = olive
          c.fill(
            new Path2D(
              "M-18 -57 L-47 -44 -65 37 -45 43 -34 4 -34 54 34 54 34 4 45 43 65 37 47 -44 18 -57Z"
            )
          )
          c.fillStyle = "#444d31"
          c.fill(new Path2D("M-20 -57 L0 -36 20 -57Z"))
          c.fillRect(-2, -36, 4, 90)
          c.fill(
            new Path2D(
              "M-23 -57 L-22 -25 0 -36 22 -25 23 -57 14 -57 0 -39 -14 -57Z"
            )
          )
          for (const x of [-28, 7]) {
            c.fillRect(x, -14, 21, 6)
            c.fillRect(x, 24, 21, 4)
          }
        } else {
          c.lineWidth = 7
          c.strokeStyle = "#a78055"
          c.beginPath()
          c.roundRect(-22, -56, 44, 58, 22)
          c.stroke()
          const canvas = c.createLinearGradient(-49, 0, 49, 0)
          canvas.addColorStop(0, "#a87b4b")
          canvas.addColorStop(0.15, "#e7c99d")
          canvas.addColorStop(0.73, "#c8a473")
          canvas.addColorStop(1, "#ad8051")
          c.fillStyle = canvas
          c.fill(new Path2D("M-49 -26H49L43 56H-43Z"))
          c.fillStyle = "#a37a4a"
          c.fillRect(-48, -23, 96, 3)
          for (const x of [-25, 19]) c.fillRect(x, -26, 6, 18)
        }
        c.restore()
        label(name, 263, y + 68, 42, ink, "left", 363)
        label(
          i
            ? t("Natural  ·  Qty 1", "Naturel  ·  1 stuk", "Asili  ·  1")
            : t("Size M  ·  Qty 1", "Maat M  ·  1 stuk", "Saizi M  ·  1"),
          264,
          y + 124,
          32,
          "#504e61"
        )
        label(euros.format(i ? 18 : 89), 840, y + 69, 40, ink, "right", 192)
        panel(64, y + 192, 776, 3, 1, "#dddce4")
      }
      panel(64, 715, 776, 117, 22, "#dedde8")
      for (const x of [103, 114, 134, 145, 162])
        panel(x, 750, x === 114 ? 13 : 6, 48, 1, ink)
      label(
        t(
          "Scan or add item",
          "Scan of voeg artikel toe",
          "Changanua au ongeza bidhaa"
        ),
        204,
        786,
        37
      )
      label(t("Total", "Totaal", "Jumla"), 958, 112, 42)
      label(total, 950, 234, 101, ink, "left", 440)
      panel(956, 306, 428, 3, 1, "#ccc6e1")
      label(t("Payment", "Betaling", "Malipo"), 958, 401, 36)
      for (const [i, name] of [
        t("Card", "Pinpas", "Kadi"),
        t("Cash", "Contant", "Pesa taslimu"),
      ].entries()) {
        const y = 454 + i * 123
        panel(956, y, 428, 102, 20, i ? "#f9f8fd" : "#cac0f5")
        label(name, 1055, y + 65, 39)
        panel(988, y + 30, 43, 43, 22, i ? "#706a81" : "#54409c")
        panel(994, y + 36, 31, 31, 16, "#fff")
        if (!i) panel(1000, y + 42, 19, 19, 10, "#54409c")
      }
      panel(956, 715, 428, 117, 22, "#30275e")
      label(
        t("Charge", "Afrekenen", "Lipisha"),
        1170,
        789,
        42,
        "#fff",
        "center"
      )
    }
    c.restore()
    // A soft strip of light crosses the outer glass and the LCD together.
    c.globalCompositeOperation = "lighter"
    const softbox = c.createLinearGradient(0, 0, 1240, 710)
    softbox.addColorStop(0, "rgba(235,243,255,.41)")
    softbox.addColorStop(0.075, "rgba(235,243,255,.10)")
    softbox.addColorStop(0.315, "rgba(235,243,255,.066)")
    softbox.addColorStop(0.324, "rgba(235,243,255,.008)")
    softbox.addColorStop(0.52, "rgba(235,243,255,0)")
    softbox.addColorStop(1, "rgba(235,243,255,.02)")
    c.fillStyle = softbox
    c.fillRect(0, 0, 1540, 1000)
  })
}

// Keep the corner radius independent of the thickness of each machined layer.
function housing(
  group: THREE.Group,
  material: THREE.Material,
  width: number,
  height: number,
  depth: number,
  radius: number,
  bevel: number,
  z: number
) {
  const path = new THREE.Shape()
  const x = width / 2 - radius,
    y = height / 2 - radius
  for (let i = 0; i < 4; i++) {
    path.absarc(
      i === 1 || i === 2 ? -x : x,
      i < 2 ? y : -y,
      radius - bevel,
      (i * Math.PI) / 2,
      ((i + 1) * Math.PI) / 2,
      false
    )
  }
  path.closePath()
  const geometry = new THREE.ExtrudeGeometry(path, {
    depth: depth - 2 * bevel,
    bevelSize: bevel,
    bevelThickness: bevel,
    bevelSegments: 3,
    curveSegments: 8,
  })
  mesh(group, geometry, material, 0, 0, z - depth / 2 + bevel)
}

function receipt(group: THREE.Group) {
  const slip = print(480, 610, (c) => {
    const tint = c.createLinearGradient(0, 0, 0, 610)
    tint.addColorStop(0, "#968e83")
    tint.addColorStop(0.18, "#f3eee6")
    tint.addColorStop(0.55, "#fffdf8")
    tint.addColorStop(1, "#f6f2ec")
    c.fillStyle = tint
    c.fillRect(0, 0, 480, 610)
    c.fillStyle = "#222022"
    c.textAlign = "center"
    c.font = "bold 49px Arial"
    c.fillText("Sayla", 240, 129)
    c.font = "26px monospace"
    c.fillText("SALE  #0748", 240, 174)
    c.textAlign = "left"
    c.fillText("Olive jacket    €89.00", 58, 248)
    c.fillText("Canvas tote     €18.00", 58, 291)
    c.fillRect(58, 321, 363, 3)
    c.font = "bold 36px monospace"
    c.fillText("TOTAL     €107.00", 56, 379)
    barcode(c, 69, 417, 78)
    c.textAlign = "center"
    c.font = "23px monospace"
    c.fillText("THANK YOU", 240, 545)
  })
  // Follow the feed roller before curling down over the front lip.
  const paper = new THREE.PlaneGeometry(0.88, 1, 40, 128)
  const p = paper.getAttribute("position")
  for (let i = 0; i < p.count; i++) {
    const t = 0.5 - p.getY(i),
      x = p.getX(i)
    const serration = t === 1 && i % 2 ? 0.009 : 0
    p.setXYZ(
      i,
      x + 0.028 * t * t,
      -1.026 +
        0.242 * Math.sin(4.4 * t) -
        0.284 * t +
        0.047 * x * t +
        serration,
      0.575 + 0.66 * Math.sin(1.72 * t) + 0.115 * t ** 5 + 0.115 * x * x * t
    )
  }
  paper.computeVertexNormals()
  const sheet = mesh(
    group,
    paper,
    new THREE.MeshStandardMaterial({
      map: slip,
      side: THREE.DoubleSide,
      roughness: 0.94,
    }),
    0,
    0,
    0
  )
  // The cut end emerges first. Advance the print by the same distance as the paper.
  const { widthSegments, heightSegments } = paper.parameters
  return (progress: number) => {
    const rows = Math.round(progress * heightSegments)
    sheet.visible = rows > 0
    paper.setDrawRange(0, rows * widthSegments * 6)
    slip.offset.y = rows / heightSegments - 1
  }
}

export function register(lang?: Lang): THREE.Group {
  const group = new THREE.Group()
  const shell = finish(0xd1cec7, 0.34, 0.26)
  const black = finish(0x15161a, 0.59)
  const alloy = finish(0xb4b4b3, 0.28, 0.79)
  const polished = finish(0xe6e6e6, 0.17, 0.93)
  const bezel = finish(0x090b10, 0.13, 0.05)

  const printer = new THREE.Group()
  group.add(printer)
  printer.rotation.x = -Math.PI / 2
  printer.position.z = 0.04
  housing(printer, black, 2.46, 1.74, 0.092, 0.19, 0.022, -1.739)
  housing(printer, alloy, 2.59, 1.855, 0.09, 0.235, 0.019, -1.661)
  housing(printer, shell, 2.61, 1.88, 0.49, 0.244, 0.052, -1.404)
  housing(printer, black, 2.568, 1.84, 0.045, 0.222, 0.009, -1.154)
  housing(printer, shell, 2.603, 1.87, 0.118, 0.238, 0.035, -1.08)

  // Thermal feed aperture, cutter edge and paper advance key.
  box(group, alloy, 1.24, 0.038, 0.166, 0.018, 0, -1.024, 0.58)
  box(group, black, 1.192, 0.027, 0.107, 0.013, 0, -1.011, 0.58)
  box(group, polished, 1.116, 0.015, 0.022, 0.007, 0, -0.999, 0.628)
  box(group, black, 0.245, 0.033, 0.128, 0.016, 0.902, -1.029, 0.58)
  box(group, alloy, 0.216, 0.05, 0.102, 0.024, 0.902, -1.015, 0.58)
  box(group, black, 0.187, 0.035, 0.017, 0.008, 0.928, -1.368, 0.977)
  box(
    group,
    new THREE.MeshBasicMaterial({ color: 0x63f4c5, toneMapped: false }),
    0.15,
    0.016,
    0.012,
    0.006,
    0.928,
    -1.368,
    0.985
  )
  for (let i = 0; i < 11; i++) {
    box(
      group,
      black,
      0.017,
      0.172,
      0.024,
      0.008,
      -1.302,
      -1.423,
      -0.534 + i * 0.064
    )
  }
  const badge = print(320, 100, (c) => {
    c.fillStyle = "#3f4145"
    c.font = "600 84px Inter, Arial, sans-serif"
    c.fillText("Sayla", 4, 76)
  })
  mesh(
    group,
    new THREE.PlaneGeometry(0.41, 0.128),
    new THREE.MeshStandardMaterial({
      map: badge,
      transparent: true,
      depthWrite: false,
    }),
    -0.808,
    -1.405,
    0.982
  )
  const feed = receipt(group)

  box(group, alloy, 1.31, 0.061, 0.67, 0.03, 0, -1.004, -0.398)
  box(group, shell, 1.16, 1.438, 0.442, 0.102, 0, -0.342, -0.398).rotation.x =
    0.13
  const hinge = mesh(
    group,
    new THREE.CylinderGeometry(0.23, 0.23, 1.34, 48),
    alloy,
    0,
    0.29,
    -0.31
  )
  hinge.rotation.z = Math.PI / 2

  const tablet = new THREE.Group()
  tablet.position.set(0, 0.6, 0)
  tablet.rotation.x = -0.235
  group.add(tablet)
  housing(tablet, alloy, 4.08, 2.68, 0.266, 0.19, 0.048, -0.078)
  housing(tablet, polished, 4.072, 2.674, 0.036, 0.186, 0.011, 0.045)
  housing(tablet, black, 4.047, 2.649, 0.039, 0.175, 0.009, 0.071)
  housing(tablet, bezel, 4.018, 2.62, 0.04, 0.163, 0.015, 0.098)
  box(tablet, polished, 0.022, 0.27, 0.067, 0.01, -2.041, 0.75, -0.069)
  box(tablet, black, 0.022, 0.152, 0.048, 0.01, -2.041, 0.42, -0.069)

  // The LCD emits its own light, while the glossy surface reflects the studio.
  const lcd = display(lang ?? "en", false)
  const screen = new THREE.MeshStandardMaterial({
    color: 0x000000,
    emissive: 0xffffff,
    emissiveMap: lcd,
    emissiveIntensity: 0.91,
    map: lcd,
    roughness: 0.16,
    alphaTest: 0.5,
    toneMapped: false,
  })
  const glass = new THREE.PlaneGeometry(3.983, 2.585)
  const sale = mesh(tablet, glass, screen, 0, 0, 0.12)
  const confirmation = screen.clone()
  confirmation.map = confirmation.emissiveMap = display(lang ?? "en", true)
  confirmation.transparent = true
  confirmation.alphaTest = 0.001
  confirmation.depthWrite = false
  const paid = mesh(tablet, glass, confirmation, 0, 0, 0.121)
  paid.visible = false
  group.userData.pose = (progress: number) => {
    const fade = THREE.MathUtils.smoothstep(progress, 0.18, 0.3)
    paid.visible = fade > 0
    sale.visible = fade < 1
    confirmation.opacity = fade
    feed(THREE.MathUtils.smoothstep(progress, 0.32, 1))
  }
  if (lang) group.userData.pose(0)
  mesh(tablet, new THREE.CircleGeometry(0.033, 32), alloy, 0, 1.239, 0.12)
  mesh(tablet, new THREE.CircleGeometry(0.027, 32), black, 0, 1.239, 0.122)
  mesh(
    tablet,
    new THREE.SphereGeometry(0.017, 20, 12),
    finish(0x10274c, 0.07, 0.5),
    0,
    1.239,
    0.117
  )
  return group
}
