import {
  BufferGeometry,
  Color,
  Float32BufferAttribute,
  LineSegments,
  PerspectiveCamera,
  Scene,
  ShaderMaterial,
  Vector4,
  WebGLRenderer,
} from "three"
import { adaptiveQuality, looks, type ApertureState } from "@/lib/aperture"

// One draw call. The first segments are the dial and the two moving arcs.
// Each strand follows a curved 3D path from the inner lip to the outer rim.
function irisGeometry(count: number) {
  const points: number[] = []
  const segment = (q: number, s: number, end: number, kind: number) => {
    points.push(q, s, kind, q, end, kind)
  }
  for (let i = 0; i < 60; i++) segment(i / 60, 105, i % 5 === 0 ? 111 : 107, 1)
  for (let i = 0; i < 64; i++) {
    segment(0, i / 64, (i + 1) / 64, 2)
    segment(0.5, i / 64, (i + 1) / 64, 2)
  }
  // Mark the leading ends of the arcs with a pair of small orbiting lights.
  for (let i = 0; i < 16; i++) {
    segment(0, i / 16, (i + 1) / 16, 3)
    segment(0.5, i / 16, (i + 1) / 16, 3)
  }
  for (let i = 0; i < count; i++) {
    for (let j = 0; j < 16; j++) segment(i / count, j / 16, (j + 1) / 16, 0)
  }
  const geometry = new BufferGeometry()
  geometry.setAttribute("position", new Float32BufferAttribute(points, 3))
  return geometry
}

const vertexShader = `
  uniform vec4 shape;
  uniform vec3 topInk, middleInk, bottomInk;
  uniform float phase, pulse, success, clockTime, listening, lightMode;
  varying vec4 ink;
  void main() {
    float q = position.x * 6.2831853;
    float u = position.y;
    float z = 0.;
    float opacity = .82;
    vec2 xy;
    if (position.z < .5) {
      q += phase * .19;
      float petal = cos(8.*q - phase);
      float radius = shape.x + shape.z*petal + pulse*12. + 2.*sin(clockTime*1.35);
      float rim = 92. + 3.*sin(4.*q+phase) + 3.*abs(pulse);
      float twist = .71 + .08*sin(phase) + .18*abs(pulse) + .06*(shape.z-3.);
      vec2 inner = radius*vec2(cos(q),sin(q));
      vec2 bend = (rim+9.)*vec2(cos(q+.21),sin(q+.21));
      vec2 outer = rim*vec2(cos(q+twist),sin(q+twist));
      xy = mix(mix(inner,bend,u),mix(bend,outer,u),u);
      xy.x += shape.w*tanh(9.*cos(q));
      z = 15.*sin(3.*q+phase+u*3.14)*sin(u*3.14);
      opacity = .69 + .22*petal + .12*cos(2.*q-phase) + z*.009;
    } else {
      float r = u;
      if(position.z > 1.5) {
        q += phase*.8 + listening*.66*sin(clockTime*2.);
        if(position.z < 2.5) q += u*mix(.32,3.14,success);
        r = 101.;
        opacity = 1.;
      }
      xy = r*vec2(cos(q),sin(q));
      if(position.z > 2.5) xy += 2.4 * vec2(cos(u*6.2831853),sin(u*6.2831853));
    }
    float h = clamp(.5 + dot(xy,vec2(.002,.0047)),0.,1.);
    vec3 color = mix(mix(topInk,middleInk,smoothstep(0.,.43,h)),bottomInk,smoothstep(.38,1.,h));
    // Preserve the hue but give fine lines more contrast on a white page.
    ink = vec4(mix(color, color*color*.94, lightMode),opacity);
    gl_Position = projectionMatrix * modelViewMatrix * vec4(xy.x,-xy.y,z,1.);
  }
`

export function createAperture(
  canvas: HTMLCanvasElement,
  sample: () => { look: ApertureState; level: number },
  ready: () => void,
  fail: () => void
) {
  const context = canvas.getContext("webgl2", {
    alpha: true,
    antialias: true,
    powerPreference: "low-power",
  })
  if (!context) throw new Error("WebGL2 unavailable")
  const renderer = new WebGLRenderer({ canvas, context, alpha: true })
  const scene = new Scene()
  const camera = new PerspectiveCamera(32, 1, 1, 600)
  camera.position.z = 410
  const uniforms = {
    shape: { value: new Vector4() },
    phase: { value: 0 },
    clockTime: { value: 0 },
    topInk: { value: new Color() },
    middleInk: { value: new Color() },
    bottomInk: { value: new Color() },
    pulse: { value: 0 },
    success: { value: 0 },
    listening: { value: 0 },
    lightMode: { value: 0 },
  }
  const material = new ShaderMaterial({
    uniforms,
    vertexShader,
    transparent: true,
    depthWrite: false,
    fragmentShader: `varying vec4 ink;
      void main(){gl_FragColor = ink;}`,
  })
  let strandCount = 168
  const mesh = new LineSegments(irisGeometry(strandCount), material)
  mesh.frustumCulled = false
  scene.add(mesh)
  const quality = adaptiveQuality()
  const host = canvas.closest("[data-orb]")
  const shape = new Vector4()
  const colors = [new Color(), new Color(), new Color()] as const
  let current: ApertureState | undefined
  let frame = 0,
    last = 0,
    drawn = 0,
    active = false,
    failed = false
  renderer.debug.onShaderError = () => {
    failed = true
  }
  const loop = (now: number) => {
    const tier = quality(last ? now - last : 0)
    last = now
    frame = requestAnimationFrame(loop)
    const compact = host?.getAttribute("data-orb") === "compact"
    const fps = compact ? Math.min(30, tier.fps) : tier.fps
    if (drawn && now - drawn < 1000 / fps - 2) return
    const dt = drawn ? Math.min(0.064, (now - drawn) / 1000) : 1 / 60
    drawn = now
    const { look, level } = sample()
    uniforms.lightMode.value = document.documentElement.classList.contains(
      "dark"
    )
      ? 0
      : 1
    // Exponential easing starts at the current pose even if interrupted mid-transition.
    // At 420 ms less than 1% of the previous pose remains.
    const ease = current ? 1 - Math.exp(-11 * dt) : 1
    if (look !== current) {
      current = look
      const [radius, rate, depth, split, top, mid, bottom] = looks[look]
      shape.set(radius, rate, depth, split)
      colors[0].set(top).convertLinearToSRGB()
      colors[1].set(mid).convertLinearToSRGB()
      colors[2].set(bottom).convertLinearToSRGB()
    }
    uniforms.shape.value.lerp(shape, ease)
    uniforms.topInk.value.lerp(colors[0], ease)
    uniforms.middleInk.value.lerp(colors[1], ease)
    uniforms.bottomInk.value.lerp(colors[2], ease)
    uniforms.success.value +=
      (Number(look === "success") - uniforms.success.value) * ease
    uniforms.listening.value +=
      (Number(look === "listening") - uniforms.listening.value) * ease
    uniforms.clockTime.value += dt
    uniforms.phase.value += dt * uniforms.shape.value.y
    uniforms.pulse.value +=
      (level - uniforms.pulse.value) * (1 - Math.exp(-19 * dt))
    const pixels = compact ? 128 : tier.pixels
    if (canvas.width !== pixels) renderer.setSize(pixels, pixels, false)
    const strands = compact ? 72 : tier.strands
    if (strandCount !== strands) {
      mesh.geometry.dispose()
      mesh.geometry = irisGeometry(strands)
      strandCount = strands
    }
    try {
      renderer.render(scene, camera)
    } catch {
      failed = true
    }
    if (failed) return fail()
    if (!active) {
      active = true
      ready()
    }
  }
  canvas.addEventListener("webglcontextlost", fail)
  return {
    visible(on: boolean) {
      cancelAnimationFrame(frame)
      last = drawn = 0
      if (on) frame = requestAnimationFrame(loop)
    },
    dispose() {
      cancelAnimationFrame(frame)
      canvas.removeEventListener("webglcontextlost", fail)
      mesh.geometry.dispose()
      material.dispose()
      renderer.dispose()
    },
  }
}
