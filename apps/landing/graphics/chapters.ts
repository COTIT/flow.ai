import * as T from "three"
import { shopParcel } from "./parcel"
import { register } from "./register"
import { studio, release, addContactShadow } from "./studio"
import type { Lang } from "../lib/site"

// One closed family of filaments. Audio-like waves travel along the torus as a question changes.
function voice() {
  const g = new T.Group()
  const positions: number[] = []
  for (let line = 0; line < 112; line++) {
    for (let i = 0; i < 384; i++)
      positions.push(i / 384, line / 112, 0, (i + 1) / 384, line / 112, 0)
  }
  // Screen-space tails follow the voice phase without covering the central waveform.
  for (let line = 0; line < 32; line++) {
    for (let i = 0; i < 256; i++)
      positions.push(i / 256, line / 31, 1, (i + 1) / 256, line / 31, 1)
  }
  const geometry = new T.BufferGeometry()
  geometry.setAttribute("position", new T.Float32BufferAttribute(positions, 3))
  const phase = { value: 0 }
  const ink = new T.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    blending: T.AdditiveBlending,
    uniforms: { phase },
    vertexShader: `
      uniform float phase;
      varying vec3 rgb;
      varying float intensity;
      void main(){
        if(position.z > .5){
          float x=position.x*2.-1., u=position.y-.5;
          float k=phase*.48+x*7.+u*2.2;
          float y=.18*sin(k)+.15*cos(x*4.-phase*.3)+.14*u*cos(k*1.3);
          float d=abs(x)*projectionMatrix[1][1]/projectionMatrix[0][0];
          intensity=.105*smoothstep(.59,1.16,d)*(1.-smoothstep(.78,1.12,abs(x)));
          rgb=mix(vec3(.38,.4,1.),vec3(.98,.63,.33),step(0.,x));
          gl_Position=vec4(x,y,.8,1.);
          return;
        }
        float t=position.x*6.2831853, a=position.y*6.2831853;
        float twist=a+3.*t+phase;
        float energy=.5+.5*sin(t*3.+.9*sin(a+phase)+phase);
        float r=1.28+.15*sin(t*4.+phase)+(.19+.34*energy)*cos(twist);
        vec3 p=vec3(r*cos(t),.83*r*sin(t),.47*sin(twist)+.54*sin(2.*t+phase));
        p.x+=.19*cos(2.*t+a+phase);
        p.y+=.18*sin(3.*t+a+phase);
        rgb=mix(vec3(.33,.19,1.),vec3(.1,.78,.66),smoothstep(-.8,.8,sin(t+phase*.22)));
        rgb=mix(rgb,vec3(.96,.49,.22),smoothstep(.2,1.,cos(t+.31)));
        intensity=.18+.22*energy+.19*cos(a*.999);
        gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.);
      }`,
    fragmentShader: `varying vec3 rgb; varying float intensity;
      void main(){gl_FragColor=vec4(rgb,intensity);}`,
  })
  const ribbons = new T.LineSegments(geometry, ink)
  ribbons.frustumCulled = false
  g.add(ribbons)
  g.userData.pose = (p: number) => {
    phase.value = p
  }
  return g
}

// Each of twelve beveled sectors represents one jacket sold. Eight in store, four online.
function sales() {
  const g = new T.Group()
  const geo = new T.Shape()
  const span = Math.PI / 6 - 0.036
  geo.absarc(0, 0, 1.54, 0, span, false)
  geo.absarc(0, 0, 0.97, span, 0, true)
  geo.closePath()
  const block = new T.ExtrudeGeometry(geo, {
    depth: 0.38,
    bevelSize: 0.018,
    bevelThickness: 0.022,
    bevelSegments: 4,
    curveSegments: 18,
  })
  block.translate(0, 0, -0.19)
  const materials = [0x9668e8, 0x40cb95].map(
    (color) =>
      new T.MeshPhysicalMaterial({
        color,
        clearcoat: 1,
        clearcoatRoughness: 0.17,
        roughness: 0.2,
        metalness: 0.57,
      })
  )
  for (let i = 0; i < 12; i++) {
    const segment = new T.Mesh(block, materials[Number(i >= 8)])
    segment.rotation.z = (i * Math.PI) / 6 + 0.018 + Math.PI / 3
    g.add(segment)
  }
  // Thin radial ticks keep the two channel totals aligned with the same scale.
  const marks: number[] = []
  for (let i = 0; i < 120; i++) {
    const a = (i * Math.PI) / 60,
      radius = i % 10 === 0 ? 2.035 : 1.963
    for (const r of [1.922, radius])
      marks.push(Math.cos(a) * r, Math.sin(a) * r, -0.21)
  }
  const scale = new T.BufferGeometry()
  scale.setAttribute("position", new T.Float32BufferAttribute(marks, 3))
  g.add(
    new T.LineSegments(
      scale,
      new T.LineBasicMaterial({
        color: 0xc4dfd9,
        transparent: true,
        opacity: 0.6,
      })
    )
  )
  g.userData.pose = (p: number, entry: number) => {
    g.children.forEach((segment, i) => {
      if (i === 12) return
      const a = segment.rotation.z + span / 2
      const d = 0.24 * p + 0.56 * (1 - entry)
      segment.position.set(
        Math.cos(a) * d,
        Math.sin(a) * d,
        (i < 8 ? -0.08 : 0.35) * p + 0.56 * (1 - entry) * Math.sin(a * 3)
      )
    })
  }
  return g
}

export function attachChapters(root: HTMLElement, lang: Lang) {
  const source = document.createElement("canvas")
  let setup: ReturnType<typeof studio> = null
  const reduced = matchMedia("(prefers-reduced-motion: reduce)")
  const builders = [voice, () => register(lang), sales, shopParcel]
  const canvases = Array.from(
    root.querySelectorAll<HTMLCanvasElement>(".module-scene canvas")
  )
  const entries = canvases.map((canvas, i) => ({
    canvas,
    i,
    model: null as T.Group | null,
    visible: false,
    start: 0,
    last: -10,
    current: 0,
    from: 0,
    target: 0,
    change: -1500,
  }))
  let frame = 0,
    dead = false
  function request() {
    if (!dead && !frame && !document.hidden)
      frame = requestAnimationFrame(render)
  }
  function stop() {
    dead = true
    cancelAnimationFrame(frame)
    for (const { canvas } of entries) delete canvas.dataset.rendered
  }
  function render(time: number) {
    frame = 0
    for (const state of entries) {
      if (!state.visible) continue
      const { canvas, i } = state
      const rect = canvas.getBoundingClientRect()
      const w = rect.width,
        h = rect.height
      if (!w || !h || rect.bottom < 0 || rect.top > innerHeight) continue
      const offset = reduced.matches
        ? 0
        : T.MathUtils.clamp(
            (rect.top + h / 2 - innerHeight / 2) / innerHeight,
            -1,
            1
          )
      const entrance = reduced.matches
        ? 1
        : 1 -
          Math.pow(1 - Math.min(1, Math.max(0, time - state.start) / 1450), 3)
      const target = Number(canvas.dataset.pose)
      if (target !== state.target) {
        state.from = state.current
        state.target = target
        state.change = time
        state.last = -10
      }
      const t = reduced.matches
        ? 1
        : T.MathUtils.smoothstep(time - state.change, 0, i === 1 ? 1280 : 930)
      const pulse = state.change && !reduced.matches ? Math.sin(t * Math.PI) : 0
      state.current = T.MathUtils.lerp(state.from, target, t)
      if (entrance < 1 || t < 1) request()
      const ratio = Math.min(devicePixelRatio, 1.6, 1250 / w)
      const width = Math.round(w * ratio),
        height = Math.round(h * ratio)
      if (
        canvas.width === width &&
        canvas.height === height &&
        state.last === offset &&
        entrance === 1 &&
        t === 1 &&
        canvas.dataset.rendered
      )
        continue
      state.last = entrance < 1 || t < 1 ? -10 : offset
      try {
        setup ??= studio(source)
        if (!setup) {
          stop()
          return
        }
        const { scene, pivot, camera, renderer, key, rim, fill } = setup
        if (!state.model) {
          const obj = builders[i]!()
          if (i === 1 || i === 3) {
            obj.traverse((m) => {
              if (m instanceof T.Mesh && !m.material.transparent) {
                m.castShadow = true
                m.receiveShadow = true
              }
            })
            const bounds = new T.Box3().setFromObject(obj, true)
            addContactShadow(
              obj,
              bounds.min.y,
              i === 3 ? 3.73 : 2.56,
              i === 3 ? 3.03 : 1.92
            )
            obj.position.copy(bounds.getCenter(new T.Vector3())).negate()
          }
          state.model = obj
        }
        const obj = state.model
        if (pivot.children[0] !== obj) {
          pivot.clear()
          pivot.add(obj)
        }
        const retail = i === 1 || i === 3
        renderer.shadowMap.enabled = key.castShadow = retail
        scene.environmentIntensity = retail ? 0.45 : 0.8
        key.intensity = retail ? 2.3 : 1.46
        rim.intensity = retail ? 1.1 : 1.8
        fill.intensity = 0.28
        renderer.toneMappingExposure = retail ? 0.82 : 0.99
        if (source.width !== width || source.height !== height)
          renderer.setSize(width, height, false)
        camera.aspect = w / h
        const size = [4.34, 5.33, 4.72, 6.52][i]!
        camera.zoom =
          4.25113 / Math.max(size / camera.aspect, [3.87, 4.88, 4.13, 5.48][i]!)
        camera.updateProjectionMatrix()
        const turn = (1 - entrance) * 1.19 + offset * 0.65
        const value = state.current
        pivot.position.set(0, 0, 0)
        if (i === 0) {
          pivot.rotation.set(0.12, 0.12 + turn * 0.5, -0.12 + turn)
          obj.userData.pose(
            entrance * 4.1 + offset * 2.6 + value * 1.85 + pulse * 1.3
          )
        } else if (i === 1) {
          pivot.rotation.set(
            0.15 + offset * 0.18,
            0.49 + turn - 0.35 * value,
            0,
            "ZXY"
          )
          obj.userData.pose(value)
        } else if (i === 2) {
          pivot.rotation.set(
            -0.54 + turn * 0.35,
            -0.24,
            turn * 1.45 - 0.12 * value,
            "ZXY"
          )
          obj.userData.pose(value, entrance)
        } else {
          pivot.rotation.set(
            0.59 + offset * 0.23,
            -0.42 - turn + 0.22 * value,
            0,
            "ZXY"
          )
          obj.userData.pose((1 - value) * entrance)
        }
        renderer.render(scene, camera)
        const context = canvas.getContext("2d")!
        if (canvas.width !== width || canvas.height !== height) {
          canvas.width = width
          canvas.height = height
        }
        context.clearRect(0, 0, width, height)
        context.drawImage(source, 0, 0)
        canvas.dataset.rendered = "true"
      } catch (error) {
        console.warn("Sayla 3D fallback", error)
        stop()
        return
      }
    }
  }
  const visibility = new IntersectionObserver((changes) => {
    for (const change of changes) {
      const state = entries.find((x) => x.canvas === change.target)!
      state.visible = change.isIntersecting
      if (state.visible) {
        if (!state.start) state.start = performance.now()
        state.last = -10
      }
    }
    request()
  })
  const observer = new MutationObserver(request)
  const size = new ResizeObserver(request)
  for (const { canvas } of entries) {
    visibility.observe(canvas)
    size.observe(canvas)
    observer.observe(canvas, {
      attributes: true,
      attributeFilter: ["data-pose"],
    })
  }
  source.addEventListener("webglcontextlost", stop)
  document.addEventListener("visibilitychange", request)
  window.addEventListener("scroll", request, { passive: true })
  reduced.addEventListener("change", request)
  return () => {
    stop()
    visibility.disconnect()
    size.disconnect()
    observer.disconnect()
    source.removeEventListener("webglcontextlost", stop)
    document.removeEventListener("visibilitychange", request)
    window.removeEventListener("scroll", request)
    reduced.removeEventListener("change", request)
    for (const { model } of entries) if (model) release(model)
    setup?.dispose()
  }
}
