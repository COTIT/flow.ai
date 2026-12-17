import * as T from "three"
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js"
export function studio(canvas: HTMLCanvasElement) {
  const context = canvas.getContext("webgl2", {
    antialias: true,
    alpha: true,
    preserveDrawingBuffer: true,
  })
  if (!context) return null
  const renderer = new T.WebGLRenderer({
    canvas,
    context,
    alpha: true,
    antialias: true,
  })
  renderer.toneMapping = T.ACESFilmicToneMapping
  renderer.toneMappingExposure = 1.12
  const scene = new T.Scene()
  const pmrem = new T.PMREMGenerator(renderer)
  const room = new RoomEnvironment()
  const env = pmrem.fromScene(room, 0.03, 0.1, 100, { size: 128 })
  room.dispose()
  pmrem.dispose()
  scene.environment = env.texture
  scene.environmentIntensity = 0.69
  const sun = (
    color: number,
    intensity: number,
    x: number,
    y: number,
    z: number
  ) => {
    const light = new T.DirectionalLight(color, intensity)
    light.position.set(x, y, z)
    scene.add(light)
    return light
  }
  const key = sun(0xfff4df, 2.15, 3, 6, 4)
  const rim = sun(0xe4e7ff, 1.8, -4, 4, -3)
  const fill = sun(0xffffff, 0.6, -3, 0.5, 3)
  renderer.shadowMap.type = T.PCFShadowMap
  key.shadow.mapSize.set(1024, 1024)
  Object.assign(key.shadow.camera, {
    left: -2.2,
    right: 2.2,
    top: 2.2,
    bottom: -2.2,
    near: 4,
    far: 12,
  })
  key.shadow.camera.updateProjectionMatrix()
  key.shadow.bias = -0.00022
  key.shadow.normalBias = 0.003
  key.shadow.radius = 3

  const pivot = new T.Group()
  scene.add(pivot)
  const camera = new T.PerspectiveCamera(24, 1, 0.05, 100)
  camera.position.set(0, 0, 10)
  return {
    renderer,
    camera,
    scene,
    key,
    rim,
    fill,
    pivot,
    dispose: () => {
      key.shadow.dispose()
      env.dispose()
      renderer.dispose()
    },
  }
}
export function release(g: T.Object3D) {
  g.traverse((m) => {
    if (m instanceof T.Mesh || m instanceof T.Line || m instanceof T.Points) {
      if (m instanceof T.InstancedMesh) m.dispose()
      m.geometry.dispose()
      for (const mat of [m.material].flat()) {
        for (const prop of Object.values(mat))
          if (prop instanceof T.Texture) prop.dispose()
        mat.dispose()
      }
    }
  })
}
export function addContactShadow(
  group: T.Group,
  floor: number,
  width: number,
  depth: number
) {
  const mat = new T.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    side: T.DoubleSide,
    vertexShader: `
      varying vec2 p;
      void main() {
        p = (uv - .5) * 5.;
        gl_Position = projectionMatrix * modelViewMatrix * vec4(position,1.);
      }`,
    fragmentShader: `
      varying vec2 p;
      void main() {
        vec2 d = max(abs(p) - vec2(.83), 0.);
        float contact = .47 * exp(-dot(d,d)*21.);
        vec2 q = p + vec2(.19,-.24);
        float soft = .29 * exp(-dot(q,q)*.78) * (1.-smoothstep(1.7,2.48,max(abs(p.x),abs(p.y))));
        gl_FragColor = vec4(.053,.042,.033,contact+soft);
      }`,
  })
  const floorShade = new T.Mesh(
    new T.PlaneGeometry(width * 2.5, depth * 2.5),
    mat
  )
  floorShade.rotation.x = -Math.PI / 2
  floorShade.position.y = floor - 0.003
  floorShade.renderOrder = -1
  group.add(floorShade)
}
