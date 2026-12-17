import * as THREE from "three"
import { RoundedBoxGeometry } from "three/addons/geometries/RoundedBoxGeometry.js"

export const finish = (color: number, roughness = 0.55, metalness = 0) =>
  new THREE.MeshStandardMaterial({ color, roughness, metalness })

export function mesh(
  group: THREE.Group,
  geometry: THREE.BufferGeometry,
  material: THREE.Material,
  x: number,
  y: number,
  z: number
) {
  const part = new THREE.Mesh(geometry, material)
  part.position.set(x, y, z)
  group.add(part)
  return part
}

export function box(
  group: THREE.Group,
  material: THREE.Material,
  width: number,
  height: number,
  depth: number,
  radius: number,
  x: number,
  y: number,
  z: number
) {
  return mesh(
    group,
    new RoundedBoxGeometry(width, height, depth, 3, radius),
    material,
    x,
    y,
    z
  )
}

export function print(
  width: number,
  height: number,
  draw: (c: CanvasRenderingContext2D) => void
) {
  const canvas = document.createElement("canvas")
  canvas.width = width
  canvas.height = height
  const context = canvas.getContext("2d")!
  draw(context)
  const texture = new THREE.CanvasTexture(canvas)
  texture.colorSpace = THREE.SRGBColorSpace
  texture.anisotropy = 4
  return texture
}

export function barcode(
  c: CanvasRenderingContext2D,
  x: number,
  y: number,
  height: number
) {
  c.fillStyle = "#27252c"
  for (const digit of "212223141123312113231213211423221231342311212223") {
    c.fillRect(x, y, +digit * 2, height)
    x += +digit * 2 + 3
  }
}
