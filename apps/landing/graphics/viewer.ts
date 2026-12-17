import * as T from "three"
import { studio, release } from "./studio"
import { glass } from "./glass"

export function mount(
  canvas: HTMLCanvasElement,
  onLoss: () => void,
  stage?: HTMLElement
) {
  const setup = studio(canvas)
  if (!setup) return null
  const { renderer, camera, scene, pivot } = setup
  const obj = glass()
  pivot.add(obj)
  const display = obj.getObjectByName("lens-draft")
  type Shot = {
    yaw: number
    pitch: number
    roll: number
    x: number
    y: number
    z: number
    span: number
    u: number
    v: number
  }
  let position = 0,
    dead = false
  const media = matchMedia("(prefers-reduced-motion: reduce)")
  function draw() {
    if (dead || !canvas.clientWidth || !canvas.clientHeight) return
    const aspect = camera.aspect
    const narrow = matchMedia(
      "(max-aspect-ratio: 94/100), (max-width: 709px)"
    ).matches
    const u = narrow ? 0.5 : 0.695,
      v = narrow ? 0.327 : 0.485
    // Shots use coordinates on the unscaled concept. Anchor each part to a screen point.
    const pose = (
      yaw: number,
      pitch: number,
      roll: number,
      x: number,
      y: number,
      z: number,
      span: number,
      px = u,
      py = v
    ): Shot => ({ yaw, pitch, roll, x, y, z, span, u: px, v: py })
    const shots = [
      pose(
        0.66,
        narrow ? 0.37 : 0.225,
        narrow ? 0.38 : 0.09,
        -4,
        0,
        -60,
        Math.max(158, (narrow ? 207 : 222) / aspect),
        0.5,
        narrow ? 0.505 : 0.535
      ),
      pose(0.48, 0.11, -0.27, -67.45, 16.25, -1.46, narrow ? 71 : 54),
      pose(1.37, 0.14, -0.22, -72.76, 16, -29.5, narrow ? 89 : 54),
      pose(1.86, -0.23, 0.39, -72.62, 16, -44, narrow ? 64 : 39),
      pose(1.27, -0.4, -0.34, -72.3, 16, -73.5, narrow ? 90 : 54),
      pose(
        -0.56,
        0.12,
        -0.06,
        29,
        0,
        -12,
        Math.max(narrow ? 138 : 68, (narrow ? 108 : 165) / aspect)
      ),
    ]
    const p = media.matches ? Math.round(position) : position
    const i = Math.floor(p),
      n = Math.round(p),
      a = shots[i]!,
      b = shots[Math.min(i + 1, shots.length - 1)]!
    const f = T.MathUtils.smoothstep(p - i, 0.08, 0.92)
    const mix = (k: keyof Shot) => T.MathUtils.lerp(a[k], b[k], f)
    if (display) display.visible = p > 4.64
    pivot.rotation.set(mix("pitch"), mix("yaw"), mix("roll"), "ZXY")
    pivot.scale.setScalar(0.018)
    const point = new T.Vector3(mix("x"), mix("y"), mix("z"))
      .applyEuler(pivot.rotation)
      .multiplyScalar(0.018)
    pivot.position.copy(point).negate()
    camera.zoom = 4.25113 / (mix("span") * 0.018)
    camera.setViewOffset(
      aspect * 2,
      2,
      (1 - 2 * mix("u")) * aspect,
      1 - 2 * mix("v"),
      aspect * 2,
      2
    )
    renderer.render(scene, camera)
    if (stage && n > 0 && n <= 5) {
      // Project the feature and its local horizontal axis through the same
      // view offset as the model. The lens display has its own local transform.
      const feature = shots[n]!
      const origin = new T.Vector3(feature.x, feature.y, feature.z)
      const axis = n === 1 ? new T.Vector3(1, 0, 0) : new T.Vector3(0, 0, 1)
      if (n === 5 && display) {
        origin.copy(display.position)
        axis.set(1, 0, 0).applyEuler(display.rotation)
      }
      const toScreen = (point: T.Vector3) => {
        const v = point.applyMatrix4(pivot.matrixWorld).project(camera)
        return new T.Vector2(
          ((v.x + 1) * canvas.clientWidth) / 2,
          ((1 - v.y) * canvas.clientHeight) / 2
        )
      }
      const center = toScreen(origin.clone())
      const vector = toScreen(origin.add(axis)).sub(center)
      const unit = canvas.clientHeight / mix("span")
      const dial = n === 1 || n === 3
      const diameter = n === 1 ? unit * 8 + 22 : unit * 3.1 + 38
      const w = dial ? diameter : vector.length() * (n === 5 ? 36 : 15.5) + 26
      const h = dial ? diameter : unit * (n === 5 ? 18 : 5.5) + 25
      const style = stage.style
      // Fade out long camera moves before the pointer can cross the transcript.
      const horizontal = Math.abs(center.x / canvas.clientWidth - u)
      const vertical = Math.abs(center.y / canvas.clientHeight - v)
      const lock =
        1 - T.MathUtils.smoothstep(Math.max(horizontal, vertical), 0.035, 0.105)
      style.setProperty("--pin-opacity", String(lock))
      style.setProperty(
        "--pin-visibility",
        lock < 0.05 || Math.abs(p - n) >= 0.4 ? "hidden" : "visible"
      )
      style.setProperty("--pin-x", center.x + "px")
      style.setProperty("--pin-y", center.y + "px")
      style.setProperty("--pin-w", w + "px")
      style.setProperty("--pin-h", h + "px")
      style.setProperty(
        "--pin-angle",
        (dial ? 0 : Math.atan2(vector.y, vector.x)) + "rad"
      )
    }
  }
  function resize() {
    const w = canvas.clientWidth,
      h = canvas.clientHeight
    if (!w || !h || dead) return
    renderer.setPixelRatio(Math.min(devicePixelRatio, 1.65, 1920 / w))
    renderer.setSize(w, h, false)
    camera.aspect = w / h
    draw()
  }
  const watcher = new ResizeObserver(resize)
  watcher.observe(canvas)
  canvas.addEventListener("webglcontextlost", onLoss)
  resize()
  return {
    seek(step: number) {
      position = T.MathUtils.clamp(step, 0, 5)
      draw()
    },
    dispose() {
      dead = true
      watcher.disconnect()
      canvas.removeEventListener("webglcontextlost", onLoss)
      release(obj)
      setup.dispose()
    },
  }
}
