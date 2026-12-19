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

type Program = { handle: WebGLProgram; uniform: Record<string, WebGLUniformLocation | null> }

export type BrushOptions = {
  stops?: readonly [string, string, string, string, string]
  speed?: number
  time?: number
  quality?: number
  intensity?: number
  soft?: number
  detail?: number
  glow?: number
  contrast?: number
  seed?: number
  pointer?: boolean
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

export const NO_MOTION = "(prefers-reduced-motion: reduce)"

export function mountBrush(canvas: HTMLCanvasElement, options: BrushOptions = {}) {
  const context = canvas.getContext("webgl", { antialias: false, alpha: false, powerPreference: "high-performance" })
  if (!context) {
    canvas.dataset.brushState = "unsupported"
    return { destroy: () => undefined }
  }
  const gl = context
  const stops = (options.stops ?? ["#111214", "#2d3138", "#565c66", "#999ea6", "#f3f3f4"]).map(hex)
  const quality = options.quality ?? 360
  const speed = options.speed ?? 1
  const seed = options.seed ?? 7
  const contrast = options.contrast ?? 1

  const buffer = gl.createBuffer()
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer)
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)

  const flow = compile(gl, FLOW, ["size", "off", "time", "intensity", "soft", "detail", "glow", "vary", "map"])
  const paint = compile(gl, PAINT, ["tex", "size", "c", "contrast"])
  if (!flow || !paint) {
    canvas.dataset.brushState = "unsupported"
    return { destroy: () => undefined }
  }

  const mapTex = gl.createTexture()
  const tex = gl.createTexture()
  const fbo = gl.createFramebuffer()
  gl.bindTexture(gl.TEXTURE_2D, mapTex)
  gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE)
  for (const key of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, key, gl.CLAMP_TO_EDGE)
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR)

  let loaded = false
  const image = new Image()
  image.decoding = "async"
  image.onload = () => {
    gl.bindTexture(gl.TEXTURE_2D, mapTex)
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, image)
    loaded = true
    wake()
  }
  image.src = "/assets/brushed-light.png"

  let flowW = 0
  let flowH = 0
  let time = options.time ?? 0
  let last = performance.now()
  let raf = 0
  let stopped = false
  let dirty = true
  let px = 0
  let py = 0
  let tx = 0
  let ty = 0
  let visible = true
  const reduce = window.matchMedia(NO_MOTION)

  function resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 1.5)
    const w = Math.max(1, Math.round(canvas.clientWidth * dpr))
    const h = Math.max(1, Math.round(canvas.clientHeight * dpr))
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w
      canvas.height = h
    }
    const max = Number(gl.getParameter(gl.MAX_RENDERBUFFER_SIZE)) || 2048
    const fh = Math.max(1, Math.min(h, quality, max))
    const fw = Math.max(1, Math.min(2048, Math.round((fh * w) / h)))
    if (!flowW || !flowH) {
      flowW = fw
      flowH = fh
      gl.bindTexture(gl.TEXTURE_2D, tex)
      for (const key of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, key, gl.CLAMP_TO_EDGE)
      for (const key of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, key, gl.LINEAR)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, flowW, flowH, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
      gl.bindFramebuffer(gl.FRAMEBUFFER, fbo)
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0)
      gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    }
  }

  function draw() {
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo)
    gl.viewport(0, 0, flowW, flowH)
    gl.useProgram(flow!.handle)
    gl.uniform2f(flow!.uniform.size, flowW, flowH)
    gl.uniform2f(flow!.uniform.off, (seed * 17.31) % 97 + px, (seed * 5.77) % 89 + py)
    gl.uniform1f(flow!.uniform.intensity, options.intensity ?? 1)
    gl.uniform1f(flow!.uniform.soft, options.soft ?? 1)
    gl.uniform1f(flow!.uniform.detail, options.detail ?? 40)
    gl.uniform1f(flow!.uniform.glow, options.glow ?? 1)
    gl.uniform1f(flow!.uniform.time, time)
    gl.uniform1f(flow!.uniform.vary, seed === 7 ? 0 : 1)
    gl.bindTexture(gl.TEXTURE_2D, mapTex)
    gl.drawArrays(gl.TRIANGLES, 0, 3)

    gl.bindFramebuffer(gl.FRAMEBUFFER, null)
    gl.viewport(0, 0, canvas.width, canvas.height)
    gl.useProgram(paint!.handle)
    gl.bindTexture(gl.TEXTURE_2D, tex)
    gl.uniform2f(paint!.uniform.size, flowW, flowH)
    gl.uniform1f(paint!.uniform.contrast, contrast)
    gl.uniform3fv(paint!.uniform.c, stops.flat())
    gl.drawArrays(gl.TRIANGLES, 0, 3)
  }

  function frame(now: number) {
    if (stopped) return
    raf = requestAnimationFrame(frame)
    const delta = Math.min((now - last) / 1000, 0.1)
    last = now
    if (!visible || document.visibilityState !== "visible") return
    if (loaded) {
      if (!reduce.matches) {
        time += delta * speed
        dirty = true
      }
      if (options.pointer && !reduce.matches) {
        tx += (px - tx) * 0.04
        ty += (py - ty) * 0.04
        px = tx
        py = ty
      }
    }
    if (!dirty || !loaded) return
    resize()
    if (!flowW || !flowH) return
    draw()
    dirty = false
    if (canvas.dataset.brushState !== "ready") canvas.dataset.brushState = "ready"
  }

  function wake() {
    last = performance.now()
    dirty = true
  }

  const onPointer = (event: PointerEvent) => {
    if (!options.pointer || reduce.matches) return
    tx = ((event.clientX / window.innerWidth) * 2 - 1) * 6
    ty = ((event.clientY / window.innerHeight) * 2 - 1) * 3
  }

  const onVisibility = () => wake()
  const onReduce = () => wake()

  const seen = new ResizeObserver(() => wake())
  seen.observe(canvas)
  const io = new IntersectionObserver((entries) => {
    visible = entries.some((entry) => entry.isIntersecting)
    if (visible) wake()
  })
  io.observe(canvas)
  document.addEventListener("visibilitychange", onVisibility)
  reduce.addEventListener("change", onReduce)
  if (options.pointer) window.addEventListener("pointermove", onPointer, { passive: true })
  resize()
  dirty = true
  raf = requestAnimationFrame(frame)

  return {
    wake,
    destroy() {
      stopped = true
      cancelAnimationFrame(raf)
      seen.disconnect()
      io.disconnect()
      document.removeEventListener("visibilitychange", onVisibility)
      reduce.removeEventListener("change", onReduce)
      window.removeEventListener("pointermove", onPointer)
      gl.deleteProgram(flow!.handle)
      gl.deleteProgram(paint!.handle)
      gl.deleteBuffer(buffer)
      gl.deleteTexture(mapTex)
      gl.deleteTexture(tex)
      gl.deleteFramebuffer(fbo)
    },
  }
}
