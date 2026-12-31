// Offline procedural Iron Man style arc reactor. Raw WebGL, no dependencies, no network.
const MESH_VS = `
attribute vec3 aPos;
attribute vec3 aNormal;
uniform mat4 uProj;
uniform mat4 uView;
uniform mat4 uModel;
varying vec3 vNormal;
varying vec3 vView;
varying float vFresnel;
void main() {
  vec4 world = uModel * vec4(aPos, 1.0);
  vec4 viewPos = uView * world;
  vNormal = normalize(mat3(uModel) * aNormal);
  vView = normalize(-viewPos.xyz);
  vFresnel = pow(1.0 - abs(dot(vNormal, vView)), 2.0);
  gl_Position = uProj * viewPos;
}
`;
const MESH_FS = `
precision mediump float;
uniform vec3 uColor;
uniform vec3 uTint;
uniform float uAlpha;
uniform float uGlow;
varying vec3 vNormal;
varying vec3 vView;
varying float vFresnel;
void main() {
  float rim = vFresnel;
  vec3 base = mix(uColor, uTint, 0.35 + 0.4 * rim);
  vec3 color = base * (0.45 + 1.5 * rim) + vec3(1.0) * pow(rim, 3.0) * 0.55;
  float alpha = clamp(uAlpha * (0.22 + 0.9 * rim) * (0.75 + 0.55 * uGlow), 0.0, 1.0);
  gl_FragColor = vec4(color * (0.55 + 0.9 * uGlow), alpha);
}
`;
const POINT_VS = `
attribute vec3 aPos;
attribute float aPhase;
uniform mat4 uProj;
uniform mat4 uView;
uniform mat4 uModel;
uniform float uTime;
uniform float uSize;
varying float vTwinkle;
void main() {
  vec3 p = aPos;
  float drift = uTime * 0.35 + aPhase * 6.2831;
  p.x += sin(drift) * 0.06;
  p.y += cos(drift * 1.31) * 0.06;
  p.z += sin(drift * 0.73) * 0.08;
  vec4 viewPos = uView * uModel * vec4(p, 1.0);
  gl_Position = uProj * viewPos;
  gl_PointSize = uSize * (0.55 + 0.45 * sin(drift * 2.0)) / max(1.0, -viewPos.z * 0.35);
  vTwinkle = 0.45 + 0.55 * abs(sin(drift * 1.7));
}
`;
const POINT_FS = `
precision mediump float;
uniform vec3 uColor;
uniform float uAlpha;
varying float vTwinkle;
void main() {
  vec2 c = gl_PointCoord - vec2(0.5);
  float d = length(c);
  if (d > 0.5) discard;
  float soft = smoothstep(0.5, 0.05, d);
  gl_FragColor = vec4(uColor * 1.4, soft * vTwinkle * uAlpha);
}
`;

const TAU = Math.PI * 2;

function mat4Identity() {
  return new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
}
function mat4Multiply(a, b) {
  const out = new Float32Array(16);
  for (let col = 0; col < 4; col++) {
    for (let row = 0; row < 4; row++) {
      out[col * 4 + row] =
        a[0 * 4 + row] * b[col * 4 + 0] +
        a[1 * 4 + row] * b[col * 4 + 1] +
        a[2 * 4 + row] * b[col * 4 + 2] +
        a[3 * 4 + row] * b[col * 4 + 3];
    }
  }
  return out;
}
function mat4Perspective(fovY, aspect, near, far) {
  const f = 1 / Math.tan(fovY / 2);
  const nf = 1 / (near - far);
  return new Float32Array([f / aspect, 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) * nf, -1, 0, 0, 2 * far * near * nf, 0]);
}
function mat4LookAt(eye, target, up) {
  const zx = eye[0] - target[0], zy = eye[1] - target[1], zz = eye[2] - target[2];
  let len = Math.hypot(zx, zy, zz) || 1;
  const z = [zx / len, zy / len, zz / len];
  const xx = up[1] * z[2] - up[2] * z[1];
  const xy = up[2] * z[0] - up[0] * z[2];
  const xz = up[0] * z[1] - up[1] * z[0];
  len = Math.hypot(xx, xy, xz) || 1;
  const x = [xx / len, xy / len, xz / len];
  const y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
  return new Float32Array([
    x[0], y[0], z[0], 0,
    x[1], y[1], z[1], 0,
    x[2], y[2], z[2], 0,
    -(x[0] * eye[0] + x[1] * eye[1] + x[2] * eye[2]),
    -(y[0] * eye[0] + y[1] * eye[1] + y[2] * eye[2]),
    -(z[0] * eye[0] + z[1] * eye[1] + z[2] * eye[2]),
    1,
  ]);
}
function mat4RotateZ(m, a) {
  const c = Math.cos(a), s = Math.sin(a);
  const r = new Float32Array([c, s, 0, 0, -s, c, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
  return mat4Multiply(m, r);
}
function mat4RotateX(m, a) {
  const c = Math.cos(a), s = Math.sin(a);
  const r = new Float32Array([1, 0, 0, 0, 0, c, s, 0, 0, -s, c, 0, 0, 0, 0, 1]);
  return mat4Multiply(m, r);
}
function mat4RotateY(m, a) {
  const c = Math.cos(a), s = Math.sin(a);
  const r = new Float32Array([c, 0, -s, 0, 0, 1, 0, 0, s, 0, c, 0, 0, 0, 0, 1]);
  return mat4Multiply(m, r);
}
function mat4Scale(m, s) {
  return mat4Multiply(m, new Float32Array([s, 0, 0, 0, 0, s, 0, 0, 0, 0, s, 0, 0, 0, 0, 1]));
}
function mat4Translate(m, x, y, z) {
  return mat4Multiply(m, new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1]));
}

function torusGeometry(radius, tube, radialSegments, tubularSegments, arc = TAU, start = 0) {
  const positions = [];
  const normals = [];
  const indices = [];
  for (let i = 0; i <= radialSegments; i++) {
    const u = (i / radialSegments) * TAU;
    const cu = Math.cos(u), su = Math.sin(u);
    for (let j = 0; j <= tubularSegments; j++) {
      const v = start + (j / tubularSegments) * arc;
      const cv = Math.cos(v), sv = Math.sin(v);
      const x = (radius + tube * cu) * cv;
      const y = (radius + tube * cu) * sv;
      const z = tube * su;
      positions.push(x, y, z);
      normals.push(cu * cv, cu * sv, su);
    }
  }
  for (let i = 0; i < radialSegments; i++) {
    for (let j = 0; j < tubularSegments; j++) {
      const a = i * (tubularSegments + 1) + j;
      const b = a + tubularSegments + 1;
      indices.push(a, b, a + 1, b, b + 1, a + 1);
    }
  }
  return { positions, normals, indices };
}

function sphereGeometry(radius, segments) {
  const positions = [];
  const normals = [];
  const indices = [];
  for (let lat = 0; lat <= segments; lat++) {
    const theta = (lat / segments) * Math.PI;
    const st = Math.sin(theta), ct = Math.cos(theta);
    for (let lon = 0; lon <= segments; lon++) {
      const phi = (lon / segments) * TAU;
      const sp = Math.sin(phi), cp = Math.cos(phi);
      const nx = st * cp, ny = ct, nz = st * sp;
      positions.push(radius * nx, radius * ny, radius * nz);
      normals.push(nx, ny, nz);
    }
  }
  for (let lat = 0; lat < segments; lat++) {
    for (let lon = 0; lon < segments; lon++) {
      const a = lat * (segments + 1) + lon;
      const b = a + segments + 1;
      indices.push(a, b, a + 1, b, b + 1, a + 1);
    }
  }
  return { positions, normals, indices };
}

function cloudGeometry(count, inner, outer) {
  const positions = [];
  const phases = [];
  let seed = 1337;
  const rand = () => {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return seed / 4294967296;
  };
  for (let i = 0; i < count; i++) {
    const z = rand() * 2 - 1;
    const t = rand() * TAU;
    const r = inner + (outer - inner) * Math.cbrt(rand());
    const s = Math.sqrt(1 - z * z);
    positions.push(r * s * Math.cos(t), r * s * Math.sin(t), r * z * 0.55);
    phases.push(rand());
  }
  return { positions, phases };
}

const STATUS = {
  idle: { color: [0.22, 0.9, 1.0], speed: 0.35, level: 0.18 },
  listening: { color: [0.3, 1.0, 0.72], speed: 0.75, level: 0.42 },
  thinking: { color: [1.0, 0.69, 0.13], speed: 1.7, level: 0.58 },
  speaking: { color: [0.52, 0.93, 1.0], speed: 0.95, level: 0.82 },
};

export function createReactorView(canvas) {
  const gl = canvas.getContext("webgl", { antialias: true, alpha: true, premultipliedAlpha: true })
  if (!gl) return null
  const reducedMotion = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches

  function compile(type, source) {
    const shader = gl.createShader(type)
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      const info = gl.getShaderInfoLog(shader)
      gl.deleteShader(shader)
      throw new Error("Shader compile failed: " + info)
    }
    return shader
  }
  function createProgram(vs, fs) {
    const program = gl.createProgram()
    gl.attachShader(program, compile(gl.VERTEX_SHADER, vs))
    gl.attachShader(program, compile(gl.FRAGMENT_SHADER, fs))
    gl.linkProgram(program)
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error("Program link failed: " + gl.getProgramInfoLog(program))
    return program
  }

  let meshProgram
  let pointProgram
  try {
    meshProgram = createProgram(MESH_VS, MESH_FS)
    pointProgram = createProgram(POINT_VS, POINT_FS)
  } catch {
    return null
  }

  const meshLoc = {
    aPos: gl.getAttribLocation(meshProgram, "aPos"),
    aNormal: gl.getAttribLocation(meshProgram, "aNormal"),
    uProj: gl.getUniformLocation(meshProgram, "uProj"),
    uView: gl.getUniformLocation(meshProgram, "uView"),
    uModel: gl.getUniformLocation(meshProgram, "uModel"),
    uColor: gl.getUniformLocation(meshProgram, "uColor"),
    uTint: gl.getUniformLocation(meshProgram, "uTint"),
    uAlpha: gl.getUniformLocation(meshProgram, "uAlpha"),
    uGlow: gl.getUniformLocation(meshProgram, "uGlow"),
  }
  const pointLoc = {
    aPos: gl.getAttribLocation(pointProgram, "aPos"),
    aPhase: gl.getAttribLocation(pointProgram, "aPhase"),
    uProj: gl.getUniformLocation(pointProgram, "uProj"),
    uView: gl.getUniformLocation(pointProgram, "uView"),
    uModel: gl.getUniformLocation(pointProgram, "uModel"),
    uTime: gl.getUniformLocation(pointProgram, "uTime"),
    uSize: gl.getUniformLocation(pointProgram, "uSize"),
    uColor: gl.getUniformLocation(pointProgram, "uColor"),
    uAlpha: gl.getUniformLocation(pointProgram, "uAlpha"),
  }

  function uploadMesh(geometry) {
    const vao = { pos: gl.createBuffer(), norm: gl.createBuffer(), index: gl.createBuffer(), count: geometry.indices.length }
    gl.bindBuffer(gl.ARRAY_BUFFER, vao.pos)
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(geometry.positions), gl.STATIC_DRAW)
    gl.bindBuffer(gl.ARRAY_BUFFER, vao.norm)
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(geometry.normals), gl.STATIC_DRAW)
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, vao.index)
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(geometry.indices), gl.STATIC_DRAW)
    return vao
  }

  const coreMesh = uploadMesh(sphereGeometry(0.52, 26))
  const reactorRings = [
    { mesh: uploadMesh(torusGeometry(0.78, 0.05, 12, 54, TAU * 0.82, 0.2)), radius: 0.78, dir: 1, speed: 0.9, tilt: 0.06 },
    { mesh: uploadMesh(torusGeometry(1.02, 0.028, 10, 60, TAU * 0.7, 1.5)), radius: 1.02, dir: -1, speed: 0.65, tilt: -0.08 },
    { mesh: uploadMesh(torusGeometry(1.28, 0.07, 12, 48, TAU * 0.42, 0.4)), radius: 1.28, dir: 1, speed: 0.5, tilt: 0.12 },
    { mesh: uploadMesh(torusGeometry(1.52, 0.03, 10, 72, TAU * 0.9, 2.1)), radius: 1.52, dir: -1, speed: 0.32, tilt: -0.04 },
    { mesh: uploadMesh(torusGeometry(1.76, 0.022, 8, 36, TAU * 0.5, 0.9)), radius: 1.76, dir: 1, speed: 0.28, tilt: 0.16 },
    { mesh: uploadMesh(torusGeometry(1.76, 0.022, 8, 36, TAU * 0.5, 0.9 + Math.PI)), radius: 1.76, dir: 1, speed: 0.28, tilt: 0.16 },
  ]
  const orbitRings = [
    { mesh: uploadMesh(torusGeometry(2.05, 0.016, 8, 96, TAU)), rx: 1.15, ry: 0.25, speed: 0.22 },
    { mesh: uploadMesh(torusGeometry(2.32, 0.012, 8, 96, TAU)), rx: -0.95, ry: 0.65, speed: -0.16 },
  ]
  const coilMesh = uploadMesh(sphereGeometry(0.085, 10))
  const coilAngles = []
  for (let i = 0; i < 12; i++) coilAngles.push((i / 12) * TAU)

  const cloud = cloudGeometry(760, 1.1, 3.1)
  const cloudBuffers = { pos: gl.createBuffer(), phase: gl.createBuffer(), count: cloud.positions.length / 3 }
  gl.bindBuffer(gl.ARRAY_BUFFER, cloudBuffers.pos)
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(cloud.positions), gl.STATIC_DRAW)
  gl.bindBuffer(gl.ARRAY_BUFFER, cloudBuffers.phase)
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(cloud.phases), gl.STATIC_DRAW)

  let status = "idle"
  let level = 0
  let currentColor = [...STATUS.idle.color]
  let width = 1, height = 1
  let pointerX = 0, pointerY = 0
  let pointerTargetX = 0, pointerTargetY = 0
  let raf = 0
  let startTime = performance.now()
  let destroyed = false

  function resize() {
    const rect = canvas.getBoundingClientRect()
    const dpr = Math.min(window.devicePixelRatio || 1, 2)
    width = Math.max(1, Math.round(rect.width * dpr))
    height = Math.max(1, Math.round(rect.height * dpr))
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width
      canvas.height = height
    }
    gl.viewport(0, 0, width, height)
  }

  function drawMesh(mesh, model, color, alpha, glow, proj, view) {
    gl.bindBuffer(gl.ARRAY_BUFFER, mesh.pos)
    gl.enableVertexAttribArray(meshLoc.aPos)
    gl.vertexAttribPointer(meshLoc.aPos, 3, gl.FLOAT, false, 0, 0)
    gl.bindBuffer(gl.ARRAY_BUFFER, mesh.norm)
    gl.enableVertexAttribArray(meshLoc.aNormal)
    gl.vertexAttribPointer(meshLoc.aNormal, 3, gl.FLOAT, false, 0, 0)
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, mesh.index)
    gl.uniformMatrix4fv(meshLoc.uModel, false, model)
    gl.uniform3fv(meshLoc.uColor, color)
    gl.uniform3f(meshLoc.uTint, Math.min(1, color[0] + 0.25), Math.min(1, color[1] + 0.12), Math.min(1, color[2] + 0.12))
    gl.uniform1f(meshLoc.uAlpha, alpha)
    gl.uniform1f(meshLoc.uGlow, glow)
    gl.drawElements(gl.TRIANGLES, mesh.count, gl.UNSIGNED_SHORT, 0)
  }

  function frame(now) {
    if (destroyed) return
    raf = requestAnimationFrame(frame)
    const t = (now - startTime) / 1000
    const spec = STATUS[status] || STATUS.idle
    const blend = 1 - Math.exp(-Math.min(0.05, 1 / 30) * 5)
    for (let i = 0; i < 3; i++) currentColor[i] += (spec.color[i] - currentColor[i]) * blend

    // Envelope: syllable-like cadence when speaking, ripple pulses while listening, spinner pulses while thinking.
    let targetLevel = spec.level
    if (status === "speaking") {
      targetLevel = 0.48 + 0.34 * Math.abs(Math.sin(t * 12.5) * 0.72 + Math.sin(t * 7.1 + 1.4) * 0.35) + 0.08 * Math.sin(t * 23.0)
    } else if (status === "listening") {
      targetLevel = 0.32 + 0.22 * (0.5 + 0.5 * Math.sin(t * 2.7)) + 0.08 * Math.sin(t * 9.1 + 0.5)
    } else if (status === "thinking") {
      targetLevel = 0.34 + 0.28 * Math.pow(0.5 + 0.5 * Math.sin(t * 5.2), 2)
    } else {
      targetLevel = 0.12 + 0.05 * Math.sin(t * 1.4)
    }
    if (reducedMotion) targetLevel = Math.min(0.55, targetLevel * 0.55 + 0.12)
    level += (Math.max(0, Math.min(1, targetLevel)) - level) * blend

    pointerX += (pointerTargetX - pointerX) * 0.06
    pointerY += (pointerTargetY - pointerY) * 0.06

    resize()
    gl.clearColor(0, 0, 0, 0)
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT)
    gl.enable(gl.BLEND)
    gl.blendFunc(gl.ONE, gl.ONE)
    gl.disable(gl.DEPTH_TEST)
    gl.enable(gl.CULL_FACE)

    const aspect = width / height
    const proj = mat4Perspective(Math.PI / 4.2, aspect, 0.1, 60)
    const sway = reducedMotion ? 0 : 1
    const eye = [pointerX * 0.9, pointerY * 0.65 + Math.sin(t * 0.4) * 0.08 * sway, 6.4 + level * 0.25]
    const view = mat4LookAt(eye, [0, 0, 0], [0, 1, 0])
    const world = mat4RotateX(mat4Identity(), 0.16 + pointerY * 0.12 + Math.sin(t * 0.23) * 0.04 * sway)
    const worldY = mat4RotateY(world, pointerX * 0.35 + Math.sin(t * 0.17) * 0.12 * sway)

    gl.useProgram(meshProgram)
    gl.uniformMatrix4fv(meshLoc.uProj, false, proj)
    gl.uniformMatrix4fv(meshLoc.uView, false, view)

    const speed = reducedMotion ? 0.18 : 1
    const color = currentColor
    const glow = 0.35 + level * 1.15

    // Core sphere: bright white-hot center with fresnel rim in state color.
    const coreScale = 0.86 + level * 0.26 + Math.sin(t * 3.1) * 0.015 * speed
    const coreModel = mat4Scale(worldY, coreScale)
    gl.uniform3fv(meshLoc.uColor, [0.82, 0.97, 1.0])
    gl.uniform3f(meshLoc.uTint, color[0], color[1], color[2])
    gl.uniform1f(meshLoc.uGlow, glow * 1.35)
    drawMesh(coreMesh, coreModel, [0.82, 0.97, 1.0], 0.85 + level * 0.15, glow * 1.35, proj, view)
    const haloModel = mat4Scale(worldY, coreScale * 1.16)
    drawMesh(coreMesh, haloModel, color, 0.28 + level * 0.25, glow, proj, view)

    // Coils around the core.
    for (let i = 0; i < coilAngles.length; i++) {
      const angle = coilAngles[i]
      const pulse = 0.4 + 0.6 * Math.abs(Math.sin(i * 0.9 + t * (status === "thinking" ? 6.0 : 2.4)))
      const radius = 0.66 + level * 0.05
      const m = mat4Scale(
        mat4RotateZ(mat4Translate(worldY, Math.cos(angle) * radius, Math.sin(angle) * radius, 0), angle),
        0.85 + pulse * 0.3,
      )
      drawMesh(coilMesh, m, color, 0.45 + pulse * 0.4, 0.4 + pulse * level, proj, view)
    }

    // Segmented reactor rings at slightly different tilts so the structure reads in 3D.
    for (const ring of reactorRings) {
      const spin = t * ring.speed * spec.speed * ring.dir * speed
      const tilt = ring.tilt * (1 + level * 0.8)
      let m = mat4RotateX(worldY, tilt)
      m = mat4RotateY(m, tilt * 0.7)
      m = mat4RotateZ(m, spin)
      const pulse = 0.65 + 0.35 * Math.sin(t * (1.2 + ring.radius) + ring.radius * 5)
      drawMesh(ring.mesh, m, color, 0.55 + 0.35 * pulse, 0.35 + level * (0.8 + pulse * 0.5), proj, view)
    }

    // Wide orbit rings with independent axes.
    for (const orbit of orbitRings) {
      let m = mat4RotateX(worldY, orbit.rx + Math.sin(t * 0.3) * 0.12 * speed)
      m = mat4RotateY(m, orbit.ry + t * orbit.speed * spec.speed * speed)
      drawMesh(orbit.mesh, m, color, 0.35 + level * 0.35, 0.3 + level * 0.5, proj, view)
    }

    // Particle field.
    gl.useProgram(pointProgram)
    gl.uniformMatrix4fv(pointLoc.uProj, false, proj)
    gl.uniformMatrix4fv(pointLoc.uView, false, view)
    const cloudModel = mat4RotateZ(worldY, t * 0.06 * spec.speed * speed)
    gl.uniformMatrix4fv(pointLoc.uModel, false, cloudModel)
    gl.uniform1f(pointLoc.uTime, t * speed + 10)
    gl.uniform1f(pointLoc.uSize, 2.4 + level * 4.2)
    gl.uniform3fv(pointLoc.uColor, color)
    gl.uniform1f(pointLoc.uAlpha, 0.35 + level * 0.65)
    gl.bindBuffer(gl.ARRAY_BUFFER, cloudBuffers.pos)
    gl.enableVertexAttribArray(pointLoc.aPos)
    gl.vertexAttribPointer(pointLoc.aPos, 3, gl.FLOAT, false, 0, 0)
    gl.bindBuffer(gl.ARRAY_BUFFER, cloudBuffers.phase)
    gl.enableVertexAttribArray(pointLoc.aPhase)
    gl.vertexAttribPointer(pointLoc.aPhase, 1, gl.FLOAT, false, 0, 0)
    gl.drawArrays(gl.POINTS, 0, cloudBuffers.count)
  }

  function onPointerMove(event) {
    const rect = canvas.getBoundingClientRect()
    if (!rect.width || !rect.height) return
    pointerTargetX = ((event.clientX - rect.left) / rect.width - 0.5) * 2
    pointerTargetY = -((event.clientY - rect.top) / rect.height - 0.5) * 2
  }
  canvas.addEventListener("pointermove", onPointerMove)
  const observer = typeof ResizeObserver !== "undefined" ? new ResizeObserver(resize) : undefined
  observer?.observe(canvas)
  window.addEventListener("resize", resize)
  resize()
  raf = requestAnimationFrame(frame)

  return {
    setStatus(next) {
      if (STATUS[next]) status = next
    },
    getLevel() {
      return level
    },
    setLevel(value) {
      const n = Number(value)
      if (Number.isFinite(n)) level = Math.max(0, Math.min(1, n))
    },
    resize,
    destroy() {
      destroyed = true
      cancelAnimationFrame(raf)
      canvas.removeEventListener("pointermove", onPointerMove)
      observer?.disconnect()
      window.removeEventListener("resize", resize)
    },
  }
}
