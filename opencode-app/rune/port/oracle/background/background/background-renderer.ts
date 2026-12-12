import mapUrl from "@/assets/backgrounds/brushed-light.png"
import { lightModes } from "./light-modes"
import { presets, presetNames, type AnimationSettings, type PresetName, type Stops } from "./background-animation"

/**
 * The WebGL side of the animated walls.
 *
 * Two kinds share one target: `brushed-light` paints its flow into a small colour texture and maps
 * that through the five stops, which keeps a full-screen shader affordable; a Light collection mode
 * is a single fragment body drawn straight to the canvas with the same head and tail around it.
 *
 * A target owns its canvas and its frame loop. The background uses one, the settings preview uses
 * another, and both read their settings through `read`, so a draft change shows in the preview
 * without touching the wall that is already applied.
 */

const VERTEX = "attribute vec2 a;void main(){gl_Position=vec4(a,0.,1.);}"

const FLOW = `precision highp float;
uniform vec2 size,off;
uniform float time,intensity,soft,detail,glow,vary;
uniform sampler2D map;
float bank=0.;
float hash(vec2 p){vec3 q=fract(p.xyx*.1031);q+=dot(q,q.yzx+33.33);return fract((q.x+q.y)*q.z);}
float noise(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
  return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),f.x),f.y)*2.-1.;}
vec3 cell(vec2 uv,float k){
  vec2 px=clamp(uv,0.,1.)*vec2(47.,26.),i=floor(px),f=fract(px),f2=f*f,f3=f2*f;
  vec2 a=(1.-f)*(1.-f)*(1.-f)/6.,b=(3.*f3-6.*f2+4.)/6.,d=f3/6.,c=1.-a-b-d;
  vec2 g0=a+b,g1=c+d,h0=i-1.+b/g0,h1=i+1.+d/g1;
  h0=clamp(h0,0.,1.)*0.+clamp(h0,vec2(0),vec2(47,26));h1=clamp(h1,vec2(0),vec2(47,26));
  vec2 s=vec2(96.,27.*40.),o=vec2(.5+bank,.5+k*27.);
  return g0.y*(g0.x*texture2D(map,(h0+o)/s).rgb+g1.x*texture2D(map,(vec2(h1.x,h0.y)+o)/s).rgb)
        +g1.y*(g0.x*texture2D(map,(vec2(h0.x,h1.y)+o)/s).rgb+g1.x*texture2D(map,(h1+o)/s).rgb);
}
vec3 at(vec2 uv,float sec){float k=clamp(sec*2.,0.,40.-1.001);return mix(cell(uv,floor(k)),cell(uv,floor(k)+1.),fract(k));}
/* 17 s loop: the last 3 s dissolve into the opening */
vec3 field(vec2 uv){
  uv+=vary*.09*vec2(noise(uv*2.+off),noise(uv*2.+off+9.));
  float t=mod(time,17.);vec3 a=at(uv,t);
  if(t<3.)a=mix(at(uv,t+17.),a,smoothstep(0.,3.,t));
  return a;
}
float grain(vec2 p){vec2 q=p*detail+off*7.-vec2(time*1.3,0.);return noise(q)*.7+noise(q*2.1+5.)*.3;}
void main(){
  vec2 uv=gl_FragCoord.xy/size;float asp=size.x/size.y;
  vec2 p=vec2(uv.x*asp,uv.y),sc=vec2(1./asp,1.);
  vec2 o=field(uv).gb*2.-1.;float a=.5*atan(o.y,o.x);vec2 d0=vec2(cos(a),sin(a));
  if(d0.y<0.)d0=-d0;
  float sum=grain(p),total=1.,len=.0115*soft;
  for(int s=0;s<2;s++){
    float sg=s==0?1.:-1.;vec2 q=p,d=d0*sg;
    for(int i=0;i<20;i++){
      if(i>0&&mod(float(i),5.)<.5){
        o=field(q*sc).gb*2.-1.;a=.5*atan(o.y,o.x);vec2 n=vec2(cos(a),sin(a));
        d=dot(n,d)<0.?-n:n;
      }
      q+=d*len;float w=1.-float(i)/21.;sum+=grain(q)*w;total+=w;
    }
  }
  float g=clamp(sum/total*2.6,-1.,1.)*intensity;
  vec2 look=uv+vec2(-d0.y,d0.x)*g*.045*sc;
  float v=field(look).r;v+=g*.075*smoothstep(.1,.75,v)+(glow-1.)*(.65-uv.y)*.4;
  v=clamp(v,0.,1.);
  gl_FragColor=vec4(floor(v*255.)/255.,fract(v*255.),0.,1.);
  bank=48.;gl_FragColor.ba=field(look).rg;
}`

const PAINT = `precision highp float;
uniform sampler2D tex;
uniform vec2 size;
uniform vec3 c[5];
uniform float contrast;
void main(){
  vec4 s=texture2D(tex,gl_FragCoord.xy/size);
  float v=clamp((s.r+s.g/255.-.5)*contrast+.5,0.,1.);
  vec3 col=v<.235?mix(c[0],c[2],v/.235):mix(c[2],c[4],(v-.235)/.765);
  vec3 d=c[1]-col,m=c[3]-col;
  col+=s.b*(d-dot(d,vec3(1./3.)))+s.a*(m-dot(m,vec3(1./3.)));
  float r=fract(52.9829189*fract(dot(gl_FragCoord.xy,vec2(.06711056,.00583715))));
  gl_FragColor=vec4(col+(r-.5)/255.,1.);
}`

const LIGHT_HEAD = `precision highp float;uniform vec2 r;uniform float t;uniform vec3 c[5];uniform vec4 z;
float h(vec2 p){vec3 q=fract(p.xyx*.1031);q+=dot(q,q.yzx+33.33);return fract((q.x+q.y)*q.z);}
float n(vec2 p){vec2 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+1.),f.x),f.y)*2.-1.;}
vec3 ramp(float v){v=clamp(v,0.,1.)*4.;vec3 o=mix(c[0],c[1],clamp(v,0.,1.));o=mix(o,c[2],clamp(v-1.,0.,1.));o=mix(o,c[3],clamp(v-2.,0.,1.));return mix(o,c[4],clamp(v-3.,0.,1.));}
vec4 fx(vec2 uv,vec2 p){`

const LIGHT_TAIL = `}
void main(){vec2 uv=gl_FragCoord.xy/r;vec4 o=fx(uv,(gl_FragCoord.xy-.5*r)/r.y);
o.rgb+=(h(gl_FragCoord.xy)-.5)/255.;
// The wall's canvas is opaque, so the look is laid over the darkest stop instead of the page
// colour the collection page used (a night blue), which keeps every body's own alpha readable.
gl_FragColor=vec4(o.rgb*o.a+c[0]*(1.-o.a),1.);}`

const SIZES = {
  "1920x1080": [1920, 1080],
  "2560x1440": [2560, 1440],
  "3840x2160": [3840, 2160],
} as const satisfies Record<string, readonly [number, number]>

type Program = {
  handle: WebGLProgram
  uniform: Record<string, WebGLUniformLocation | null>
}

export type Target = {
  canvas: HTMLCanvasElement
  read: () => AnimationSettings
  /** The settings preview: sized to the element instead of the saved resolution. */
  preview?: boolean
  onCycle?: (name: PresetName, colors: Stops) => void
}

export type Animation = {
  destroy: () => void
  /** Redraws at the next frame even when nothing moved, for a settings change that is not eased. */
  wake: () => void
}

const hex = (value: string) => [1, 3, 5].map((index) => parseInt(value.slice(index, index + 2), 16) / 255)

const modeOf = (id: string) => lightModes.find((item) => item.id === id)

const compile = (gl: WebGLRenderingContext, fragment: string, names: readonly string[]): Program => {
  const handle = gl.createProgram()

  if (!handle) throw new Error("The background renderer could not start.")

  for (const [type, source] of [
    [gl.VERTEX_SHADER, VERTEX],
    [gl.FRAGMENT_SHADER, fragment],
  ] as const) {
    const shader = gl.createShader(type)

    if (!shader) throw new Error("The background renderer could not start.")
    gl.shaderSource(shader, source)
    gl.compileShader(shader)

    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "")
    gl.attachShader(handle, shader)
  }

  gl.bindAttribLocation(handle, 0, "a")
  gl.linkProgram(handle)
  const uniform: Record<string, WebGLUniformLocation | null> = {}

  for (const name of names) uniform[name] = gl.getUniformLocation(handle, name)

  return { handle, uniform }
}

/** Starts drawing on this canvas. The caller owns the canvas element; this owns the GPU objects and the loop. */
export function createAnimation(target: Target): Animation {
  const canvas = target.canvas
  const context = canvas.getContext("webgl", { antialias: false, alpha: false, powerPreference: "high-performance" })

  if (!context) return { destroy: () => undefined, wake: () => undefined }
  // Bound once so the frame closures keep the narrowed type instead of the nullable return.
  const gl = context

  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)

  const programs = new Map<string, Program>()
  const mapTex = gl.createTexture()
  const tex = gl.createTexture()
  const fbo = gl.createFramebuffer()
  gl.bindTexture(gl.TEXTURE_2D, mapTex)
  gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)

  for (const key of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, key, gl.CLAMP_TO_EDGE)

  const image = new Image()
  image.onload = () => {
    gl.bindTexture(gl.TEXTURE_2D, mapTex)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, image)
    wake()
  }

  image.src = mapUrl

  let width = 0
  let height = 0
  let time = 0
  let last = performance.now()
  let due = 0
  let raf = 0
  let stopped = false
  let colors = target.read().colors.map(hex)
  let goal: number[][] | undefined
  let cycleAt = 0
  let cycleFrom: number[][] = []
  let cycleIndex = 0
  let dirty = true

  const program = (id: string) => {
    const cached = programs.get(id)

    if (cached) return cached
    const mode = modeOf(id)

    if (!mode) return undefined
    const built = compile(gl, LIGHT_HEAD + mode.body + LIGHT_TAIL, ["r", "t", "c", "z"])
    programs.set(id, built)

    return built
  }

  const brushed = () => {
    const cached =
      programs.get("brushed-flow") ??
      compile(gl, FLOW, ["size", "off", "time", "intensity", "soft", "detail", "glow", "vary", "map"])

    programs.set("brushed-flow", cached)

    const paint =
      programs.get("brushed-paint") ??
      compile(gl, PAINT, ["tex", "size", "c", "contrast"])

    programs.set("brushed-paint", paint)

    return { flow: cached, paint }
  }

  function resize() {
    const settings = target.read()
    const pixel = Math.min(window.devicePixelRatio || 1, 2)

    const [wantWidth, wantHeight] = target.preview
      ? [Math.round(canvas.clientWidth * pixel), Math.round(canvas.clientHeight * pixel)]
      : settings.resolution === "native"
        ? [Math.round(innerWidth * pixel), Math.round(innerHeight * pixel)]
        : SIZES[settings.resolution]

    if (!wantWidth || !wantHeight) return
    const max = Number(gl.getParameter(gl.MAX_RENDERBUFFER_SIZE))
    const scale = Math.min(1, max / wantWidth, max / wantHeight)
    const nextWidth = Math.max(1, Math.floor(wantWidth * scale))
    const nextHeight = Math.max(1, Math.floor(wantHeight * scale))

    if (canvas.width === nextWidth && canvas.height === nextHeight) return
    canvas.width = nextWidth
    canvas.height = nextHeight
    const flowHeight = Math.min(nextHeight, target.preview ? 360 : settings.quality)
    width = Math.min(2048, Math.round((flowHeight * nextWidth) / nextHeight))
    height = flowHeight
    gl.bindTexture(gl.TEXTURE_2D, tex)

    for (const key of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, key, gl.CLAMP_TO_EDGE)

    for (const key of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, key, gl.LINEAR)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo)
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0)
  }

  function draw(settings: AnimationSettings) {
    if (settings.mode === "brushed-light") {
      const { flow, paint } = brushed()
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo)
      gl.viewport(0, 0, width, height)
      gl.useProgram(flow.handle)
      gl.uniform2f(flow.uniform.size, width, height)
      gl.uniform2f(flow.uniform.off, (settings.seed * 17.31) % 97, (settings.seed * 5.77) % 89)
      gl.uniform1f(flow.uniform.intensity, settings.intensity)
      gl.uniform1f(flow.uniform.soft, settings.soft)
      gl.uniform1f(flow.uniform.detail, settings.detail)
      gl.uniform1f(flow.uniform.glow, settings.glow)
      gl.uniform1f(flow.uniform.time, time)
      gl.uniform1f(flow.uniform.vary, settings.seed === 7 ? 0 : 1)
      gl.bindTexture(gl.TEXTURE_2D, mapTex)
      gl.drawArrays(gl.TRIANGLES, 0, 3)

      gl.bindFramebuffer(gl.FRAMEBUFFER, null)
      gl.viewport(0, 0, canvas.width, canvas.height)
      gl.useProgram(paint.handle)
      gl.bindTexture(gl.TEXTURE_2D, tex)
      gl.uniform2f(paint.uniform.size, canvas.width, canvas.height)
      gl.uniform1f(paint.uniform.contrast, settings.contrast)
      gl.uniform3fv(paint.uniform.c, colors.flat())
      gl.drawArrays(gl.TRIANGLES, 0, 3)

      return
    }

    const mode = modeOf(settings.mode)
    const light = program(settings.mode)

    if (!mode || !light) return
    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    gl.viewport(0, 0, canvas.width, canvas.height)
    gl.useProgram(light.handle)
    gl.uniform2f(light.uniform.r, canvas.width, canvas.height)
    gl.uniform1f(light.uniform.t, time)
    gl.uniform3fv(light.uniform.c, colors.flat())
    gl.uniform4fv(light.uniform.z, mode.z)
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }

  function cycle(settings: AnimationSettings, delta: number) {
    cycleAt += delta
    const next = presets[presetNames[(cycleIndex + 1) % presetNames.length]].map(hex)
    const mix = Math.min(1, cycleAt / 8)
    const eased = mix * mix * (3 - 2 * mix)
    colors = (cycleFrom.length ? cycleFrom : colors).map((stop, index) =>
      stop.map((value, channel) => value + (next[index][channel] - value) * eased),
    )

    if (cycleAt < 12) return
    cycleIndex = (cycleIndex + 1) % presetNames.length
    cycleAt = 0
    cycleFrom = next
    const name = presetNames[cycleIndex]
    target.onCycle?.(name, presets[name])
    wake()
  }

  function ease(delta: number) {
    if (!goal) return
    const amount = 1 - Math.exp(-delta * 4)
    let left = 0
    colors = colors.map((stop, index) =>
      stop.map((value, channel) => {
        const difference = goal![index][channel] - value
        left = Math.max(left, Math.abs(difference))

        return value + difference * amount
      }),
    )

    if (left < 0.003) {
      colors = goal
      goal = undefined
    }
  }

  function frame(now: number) {
    if (stopped) return
    raf = requestAnimationFrame(frame)
    const settings = target.read()
    const next = settings.colors.map(hex)
    const same = next.every((stop, index) => colors[index]?.every((value, channel) => Math.abs(value - stop[channel]) < 1e-6))

    if (!same && !settings.cycle) {
      goal = next
      dirty = true
    }

    if (document.visibilityState !== "visible") return
    const cap = settings.fps

    if (cap) {
      if (now < due - 2) return
      due = Math.max(due + 1000 / cap, now)
    }

    const delta = Math.min((now - last) / 1000, 0.1)
    last = now

    if (!settings.paused) {
      time += delta * settings.speed

      if (settings.cycle) cycle(settings, delta)
      else ease(delta)
      dirty = true
    }

    // A paused wall still paints once: on the first frame, after a resize, and after a mode change.
    if (!dirty) return
    resize()

    // The preview mounts inside a panel that may not have a size yet; keep the frame owed until it does.
    if (!canvas.width || !canvas.height) return
    draw(settings)
    dirty = false
  }

  function wake() {
    due = 0
    last = performance.now()
    dirty = true
  }

  // The window resizes the wall and the panel sizes the preview, both after mount; observe the
  // element so a size that was zero at mount still gets painted once it has one.
  const seen = new ResizeObserver(() => wake())
  seen.observe(canvas)
  resize()
  raf = requestAnimationFrame(frame)

  return {
    destroy() {
      stopped = true
      seen.disconnect()
      cancelAnimationFrame(raf)

      for (const item of programs.values()) gl.deleteProgram(item.handle)
      gl.deleteTexture(mapTex)
      gl.deleteTexture(tex)
      gl.deleteFramebuffer(fbo)
    },
    wake,
  }
}
