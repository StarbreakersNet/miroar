import { paintLandscape } from "@/utils/landscape/painter";
import { FRAGMENT_SHADER, VERTEX_SHADER } from "@/utils/landscape/shader";
import type { Landscape } from "@/utils/landscape/timeline";

export interface Scene {
  landscape: Landscape;
  width: number;
  height: number;
  pixelRatio: number;
  seconds: number;
  boatX: number;
  reflectionX: number;
}

export interface LandscapeRenderer {
  draw(scene: Scene): void;
}

type Uniforms = Record<string, WebGLUniformLocation | null>;

function compile(gl: WebGLRenderingContext, type: number, source: string) {
  const shader = gl.createShader(type)!;
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  return shader;
}

function createProgram(gl: WebGLRenderingContext): Uniforms | null {
  const program = gl.createProgram()!;
  gl.attachShader(program, compile(gl, gl.VERTEX_SHADER, VERTEX_SHADER));
  gl.attachShader(program, compile(gl, gl.FRAGMENT_SHADER, FRAGMENT_SHADER));
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    console.error("Landscape shader refused:", gl.getProgramInfoLog(program));
    return null;
  }
  gl.useProgram(program);

  // One triangle larger than the canvas covers it without a diagonal seam
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const corner = gl.getAttribLocation(program, "corner");
  gl.enableVertexAttribArray(corner);
  gl.vertexAttribPointer(corner, 2, gl.FLOAT, false, 0, 0);

  const count = gl.getProgramParameter(program, gl.ACTIVE_UNIFORMS) as number;
  const names = Array.from(
    { length: count },
    (_, index) => gl.getActiveUniform(program, index)!.name
  );
  return Object.fromEntries(names.map(name => [name, gl.getUniformLocation(program, name)]));
}

function drawWithWebGl(gl: WebGLRenderingContext, uniforms: Uniforms, scene: Scene) {
  const { landscape, width, height, pixelRatio } = scene;
  const { palette } = landscape;
  gl.viewport(0, 0, gl.drawingBufferWidth, gl.drawingBufferHeight);
  gl.uniform2f(uniforms.size, width, height);
  gl.uniform2f(uniforms.sun, landscape.sunX, landscape.sunY);
  gl.uniform1f(uniforms.pixelRatio, pixelRatio);
  gl.uniform1f(uniforms.time, scene.seconds);
  gl.uniform1f(uniforms.horizon, landscape.horizon);
  gl.uniform1f(uniforms.night, landscape.night);
  gl.uniform1f(uniforms.day, landscape.day);
  gl.uniform1f(uniforms.sunRadius, landscape.sunRadius);
  gl.uniform1f(uniforms.frameAlpha, landscape.frameAlpha);
  gl.uniform1f(uniforms.frameHalfWidth, landscape.frameHalfWidth);
  gl.uniform1f(uniforms.frameHeight, landscape.frameHeight);
  gl.uniform1f(uniforms.boatX, scene.boatX);
  gl.uniform1f(uniforms.reflectionX, scene.reflectionX);
  gl.uniform1f(uniforms.boatAlpha, landscape.boatAlpha);
  gl.uniform3fv(uniforms.skyTop, palette.skyTop);
  gl.uniform3fv(uniforms.skyMiddle, palette.skyMiddle);
  gl.uniform3fv(uniforms.skyLow, palette.skyLow);
  gl.uniform3fv(uniforms.farRidge, palette.farRidge);
  gl.uniform3fv(uniforms.nearRidge, palette.nearRidge);
  gl.drawArrays(gl.TRIANGLES, 0, 3);
}

function createPainter(canvas: HTMLCanvasElement): LandscapeRenderer | null {
  const context = canvas.getContext("2d");
  return context && { draw: scene => paintLandscape(context, scene) };
}

/** The shader, or a simpler 2D drawing in a browser without WebGL. */
export function createRenderer(canvas: HTMLCanvasElement): LandscapeRenderer | null {
  const gl = canvas.getContext("webgl", {
    antialias: false,
    alpha: false,
    powerPreference: "low-power",
  });
  if (!gl) {
    return createPainter(canvas);
  }

  let uniforms = createProgram(gl);
  canvas.addEventListener("webglcontextlost", event => {
    // Without this, the browser never gives the context back
    event.preventDefault();
    uniforms = null;
  });
  canvas.addEventListener("webglcontextrestored", () => {
    uniforms = createProgram(gl);
  });
  return {
    draw(scene) {
      if (uniforms) {
        drawWithWebGl(gl, uniforms, scene);
      }
    },
  };
}
