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

const SIZES = {
  "1920x1080": [1920, 1080],
  "2560x1440": [2560, 1440],
  "3840x2160": [3840, 2160],
} as const

export const presets = {
  Original: ["#121d42", "#23416f", "#434e70", "#817288", "#f7edee"],
  Sunset: ["#240b32", "#6a1b5c", "#b4476f", "#ef9a7e", "#fff0dc"],
  Aurora: ["#041d27", "#0a4a52", "#168066", "#78cfa8", "#e9fcf1"],
  Ocean: ["#06122f", "#0c3f77", "#1b7fb0", "#6fcbd3", "#eef9ff"],
  Mono: ["#111214", "#2d3138", "#565c66", "#999ea6", "#f3f3f4"],
  Ember: ["#2a0509", "#6e1216", "#a93d17", "#e58e24", "#ffedc4"],
} as const

export type Stops = readonly [string, string, string, string, string]

export type BrushOptions = {
  colors?: Stops
  seed?: number
  quality?: number
  fps?: number
  speed?: number
  intensity?: number
  soft?: number
  detail?: number
  contrast?: number
  glow?: number
  resolution?: "native" | keyof typeof SIZES
}

type Settings = Required<Omit<BrushOptions, "colors">> & { colors: Stops; paused: boolean }

type Program = {
  handle: WebGLProgram
  uniform: Record<string, WebGLUniformLocation | null>
}

const hex = (value: string) => [1, 3, 5].map((index) => parseInt(value.slice(index, index + 2), 16) / 255)

const compile = (gl: WebGLRenderingContext, fragment: string, names: readonly string[]): Program | undefined => {
  const handle = gl.createProgram()
  if (!handle) return undefined

  for (const [type, source] of [
    [gl.VERTEX_SHADER, VERTEX],
    [gl.FRAGMENT_SHADER, fragment],
  ] as const) {
    const shader = gl.createShader(type)
    if (!shader) return undefined
    gl.shaderSource(shader, source)
    gl.compileShader(shader)
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      gl.deleteShader(shader)
      gl.deleteProgram(handle)
      return undefined
    }
    gl.attachShader(handle, shader)
    gl.deleteShader(shader)
  }

  gl.bindAttribLocation(handle, 0, "a")
  gl.linkProgram(handle)
  if (!gl.getProgramParameter(handle, gl.LINK_STATUS)) {
    gl.deleteProgram(handle)
    return undefined
  }

  const uniform: Record<string, WebGLUniformLocation | null> = {}
  for (const name of names) uniform[name] = gl.getUniformLocation(handle, name)
  return { handle, uniform }
}

const reduced = () => globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true

export function mountBrush(canvas: HTMLCanvasElement, options: BrushOptions = {}) {
  const context = canvas.getContext("webgl", { antialias: false, alpha: false, powerPreference: "high-performance" })
  if (!context) {
    canvas.dataset.brushState = "unsupported"
    return { destroy: () => undefined, wake: () => undefined }
  }
  const gl = context

  const settings: Settings = {
    colors: options.colors ?? presets.Original,
    seed: options.seed ?? 7,
    quality: options.quality ?? 540,
    fps: options.fps ?? 30,
    speed: options.speed ?? 1,
    intensity: options.intensity ?? 1,
    soft: options.soft ?? 1,
    detail: options.detail ?? 40,
    contrast: options.contrast ?? 1,
    glow: options.glow ?? 1,
    resolution: options.resolution ?? "native",
    paused: reduced(),
  }

  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer())
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)

  const flow = compile(gl, FLOW, ["size", "off", "time", "intensity", "soft", "detail", "glow", "vary", "map"])
  const paint = compile(gl, PAINT, ["tex", "size", "c", "contrast"])
  if (!flow || !paint) {
    canvas.dataset.brushState = "unsupported"
    return { destroy: () => undefined, wake: () => undefined }
  }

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
    loaded = true
    wake()
  }
  image.src = "/assets/brushed-light.png"

  let width = 0
  let height = 0
  let time = 0
  let last = performance.now()
  let due = 0
  let raf = 0
  let stopped = false
  let dirty = true
  let loaded = false

  const resize = () => {
    const pixel = Math.min(window.devicePixelRatio || 1, 2)
    const [wantWidth, wantHeight] =
      settings.resolution === "native"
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
    const flowHeight = Math.min(nextHeight, settings.quality)
    width = Math.min(2048, Math.round((flowHeight * nextWidth) / nextHeight))
    height = flowHeight
    gl.bindTexture(gl.TEXTURE_2D, tex)
    for (const key of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, key, gl.CLAMP_TO_EDGE)
    for (const key of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, key, gl.LINEAR)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo)
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0)
  }

  const draw = () => {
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
    gl.uniform3fv(paint.uniform.c, settings.colors.map(hex).flat())
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }

  const frame = (now: number) => {
    if (stopped) return
    raf = requestAnimationFrame(frame)

    if (document.visibilityState !== "visible") return
    const cap = settings.fps
    if (cap) {
      if (now < due - 2) return
      due = Math.max(due + 1000 / cap, now)
    }

    const delta = Math.min((now - last) / 1000, 0.1)
    last = now
    settings.paused = reduced()
    if (!settings.paused) {
      time += delta * settings.speed
      dirty = true
    }
    if (!dirty || !loaded) return
    resize()
    if (!canvas.width || !canvas.height) return
    draw()
    dirty = false
    if (canvas.dataset.brushState !== "ready") canvas.dataset.brushState = "ready"
  }

  function wake() {
    due = 0
    last = performance.now()
    dirty = true
  }

  const seen = new ResizeObserver(() => wake())
  seen.observe(canvas)
  resize()
  raf = requestAnimationFrame(frame)

  return {
    wake,
    destroy() {
      stopped = true
      seen.disconnect()
      cancelAnimationFrame(raf)
      gl.deleteProgram(flow.handle)
      gl.deleteProgram(paint.handle)
      gl.deleteTexture(mapTex)
      gl.deleteTexture(tex)
      gl.deleteFramebuffer(fbo)
    },
  }
}
