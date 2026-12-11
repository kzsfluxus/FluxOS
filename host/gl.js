// FluxOS mesh renderer: draws ABI "FXM1" frame buffers with WebGL2.
// Classic script (works from file://); exposes window.FluxGL.
'use strict';
(() => {
  const MAGIC = 0x314d5846; // "FXM1"
  const TEX_SET = 1;
  const TEX_FREE = 2;
  const FLAG_PATCH = 1;
  const FLAG_LINEAR = 2;
  const VERTEX_BYTES = 20;
  const DRAW_BYTES = 28;

  const VS = `#version 300 es
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in vec4 a_color;
uniform vec2 u_screen;
out vec2 v_uv;
out vec4 v_color;
void main() {
  v_uv = a_uv;
  v_color = a_color;
  gl_Position = vec4(a_pos.x * 2.0 / u_screen.x - 1.0, 1.0 - a_pos.y * 2.0 / u_screen.y, 0.0, 1.0);
}`;

  // Premultiplied colors, blended in gamma space: same math as the software rasterizer.
  const FS = `#version 300 es
precision highp float;
uniform sampler2D u_tex;
in vec2 v_uv;
in vec4 v_color;
out vec4 o_color;
void main() {
  o_color = v_color * texture(u_tex, v_uv);
}`;

  function compile(gl, type, src) {
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    return s;
  }

  class MeshRenderer {
    /** @param {HTMLCanvasElement} canvas */
    constructor(canvas, { preserve = false } = {}) {
      this.canvas = canvas;
      this.preserve = preserve;
      this.textures = new Map(); // id → { w, h, data: Uint8Array (CPU copy), linear, tex }
      this.lost = false;
      this.onRestore = null;
      this.init();
      canvas.addEventListener('webglcontextlost', (e) => {
        e.preventDefault(); // allow restoration
        this.lost = true;
      });
      canvas.addEventListener('webglcontextrestored', () => {
        this.init();
        for (const [, t] of this.textures) this.upload(t);
        this.lost = false;
        if (this.onRestore) this.onRestore();
      });
    }

    static supported() {
      try {
        return !!document.createElement('canvas').getContext('webgl2');
      } catch {
        return false;
      }
    }

    init() {
      const gl = this.canvas.getContext('webgl2', {
        alpha: false,
        antialias: false,
        depth: false,
        stencil: false,
        premultipliedAlpha: true,
        preserveDrawingBuffer: this.preserve,
      });
      if (!gl) throw new Error('WebGL2 nem elérhető');
      this.gl = gl;
      const p = gl.createProgram();
      gl.attachShader(p, compile(gl, gl.VERTEX_SHADER, VS));
      gl.attachShader(p, compile(gl, gl.FRAGMENT_SHADER, FS));
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
      this.program = p;
      this.uScreen = gl.getUniformLocation(p, 'u_screen');
      this.uTex = gl.getUniformLocation(p, 'u_tex');

      this.vao = gl.createVertexArray();
      gl.bindVertexArray(this.vao);
      this.vbo = gl.createBuffer();
      this.ibo = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, this.vbo);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.ibo);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, VERTEX_BYTES, 0);
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 2, gl.FLOAT, false, VERTEX_BYTES, 8);
      gl.enableVertexAttribArray(2);
      gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, VERTEX_BYTES, 16);
      gl.bindVertexArray(null);
    }

    /** (Re)creates the GL texture for a CPU-side texture record. */
    upload(t) {
      const gl = this.gl;
      t.tex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, t.tex);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, t.w, t.h, 0, gl.RGBA, gl.UNSIGNED_BYTE, t.data);
      const f = t.linear ? gl.LINEAR : gl.NEAREST;
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, f);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, f);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    }

    setTexture(id, x, y, w, h, flags, pixels) {
      const gl = this.gl;
      const linear = (flags & FLAG_LINEAR) !== 0;
      if (flags & FLAG_PATCH) {
        const t = this.textures.get(id);
        if (!t) throw new Error(`Folt nem létező textúrára: ${id}`);
        if (x + w > t.w || y + h > t.h) throw new Error(`A folt kilóg a textúrából: ${id}`);
        for (let row = 0; row < h; row++) {
          t.data.set(pixels.subarray(row * w * 4, (row + 1) * w * 4), ((y + row) * t.w + x) * 4);
        }
        if (!this.lost) {
          gl.bindTexture(gl.TEXTURE_2D, t.tex);
          gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, w, h, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        }
        return;
      }
      const old = this.textures.get(id);
      if (old && old.tex && !this.lost) gl.deleteTexture(old.tex);
      const t = { w, h, linear, data: pixels.slice(), tex: null };
      this.textures.set(id, t);
      if (!this.lost) this.upload(t);
    }

    freeTexture(id) {
      const t = this.textures.get(id);
      if (!t) return;
      if (t.tex && !this.lost) this.gl.deleteTexture(t.tex);
      this.textures.delete(id);
    }

    /**
     * Draws one frame buffer.
     * @param {ArrayBuffer} buffer  usually the app's wasm memory
     * @param {number} ptr, len     the frame inside `buffer`
     * @param {number} cssW, cssH   logical size the app laid out for
     * @param {number} dpr          device pixel ratio (canvas is cssW·dpr wide)
     */
    draw(buffer, ptr, len, cssW, cssH, dpr) {
      const dv = new DataView(buffer, ptr, len);
      let o = 0;
      const u32 = () => {
        const v = dv.getUint32(o, true);
        o += 4;
        return v;
      };
      if (len < 24 || u32() !== MAGIC) throw new Error('Hibás képkockapuffer (magic)');
      const nTex = u32(), nDraw = u32(), nV = u32(), nI = u32(), clear = u32();

      // Texture commands are applied even while the context is lost (CPU copies stay current).
      for (let i = 0; i < nTex; i++) {
        const kind = u32();
        if (kind === TEX_SET) {
          const id = u32(), x = u32(), y = u32(), w = u32(), h = u32(), flags = u32();
          const n = w * h * 4;
          if (o + n > len) throw new Error('Hibás képkockapuffer (textúra)');
          this.setTexture(id, x, y, w, h, flags, new Uint8Array(buffer, ptr + o, n));
          o += n;
        } else if (kind === TEX_FREE) {
          this.freeTexture(u32());
        } else {
          throw new Error(`Ismeretlen textúraparancs: ${kind}`);
        }
      }
      const drawOff = o;
      const vOff = drawOff + nDraw * DRAW_BYTES;
      const iOff = vOff + nV * VERTEX_BYTES;
      if (iOff + nI * 4 > len) throw new Error('Hibás képkockapuffer (méret)');
      if (this.lost) return;

      const gl = this.gl;
      const W = this.canvas.width, H = this.canvas.height;
      gl.viewport(0, 0, W, H);
      gl.disable(gl.SCISSOR_TEST);
      gl.clearColor((clear & 255) / 255, ((clear >>> 8) & 255) / 255, ((clear >>> 16) & 255) / 255, 1);
      gl.clear(gl.COLOR_BUFFER_BIT);
      if (nDraw === 0) return;

      gl.useProgram(this.program);
      gl.uniform2f(this.uScreen, cssW, cssH);
      gl.uniform1i(this.uTex, 0);
      gl.activeTexture(gl.TEXTURE0);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.enable(gl.SCISSOR_TEST);
      gl.bindVertexArray(this.vao);
      // Upload straight from wasm memory; no JS-side copy.
      gl.bindBuffer(gl.ARRAY_BUFFER, this.vbo);
      gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(buffer, ptr + vOff, nV * VERTEX_BYTES), gl.STREAM_DRAW);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(buffer, ptr + iOff, nI * 4), gl.STREAM_DRAW);

      for (let i = 0; i < nDraw; i++) {
        const b = drawOff + i * DRAW_BYTES;
        const x0 = Math.max(0, Math.round(dv.getFloat32(b, true) * dpr));
        const y0 = Math.max(0, Math.round(dv.getFloat32(b + 4, true) * dpr));
        const x1 = Math.min(W, Math.round(dv.getFloat32(b + 8, true) * dpr));
        const y1 = Math.min(H, Math.round(dv.getFloat32(b + 12, true) * dpr));
        const tex = this.textures.get(dv.getUint32(b + 16, true));
        const first = dv.getUint32(b + 20, true);
        const count = dv.getUint32(b + 24, true);
        if (x1 <= x0 || y1 <= y0 || !tex || count === 0) continue;
        if (first + count > nI) throw new Error('Hibás képkockapuffer (index)');
        gl.scissor(x0, H - y1, x1 - x0, y1 - y0);
        gl.bindTexture(gl.TEXTURE_2D, tex.tex);
        gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_INT, first * 4);
      }
      gl.bindVertexArray(null);
    }
  }

  window.FluxGL = { MeshRenderer, MAGIC };
})();
