// The WebGL helpers both pages use.

/** `VIEW` goes in front of every vertex shader: the page's own camera. */
export function tools(gl, VIEW) {
  function program(vertex, fragment) {
    const p = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, VIEW + vertex], [gl.FRAGMENT_SHADER, "#version 300 es\nprecision highp float; out vec4 color;\n" + fragment]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, source);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      gl.attachShader(p, s);
    }
    gl.linkProgram(p);
    const at = {};
    for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) {
      const { name } = gl.getActiveUniform(p, i);
      at[name] = gl.getUniformLocation(p, name);
    }
    return { p, at };
  }
  /** A buffer of floats laid out as `sizes`, one vertex attribute each. */
  function mesh(sizes, each = 0) {
    const vao = gl.createVertexArray(), buffer = gl.createBuffer(), stride = sizes.reduce((a, b) => a + b);
    gl.bindVertexArray(vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    let offset = 0;
    sizes.forEach((size, i) => {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, size, gl.FLOAT, false, stride * 4, offset * 4);
      gl.vertexAttribDivisor(i, each);
      offset += size;
    });
    return {
      vao, count: 0,
      fill(data, usage = gl.STATIC_DRAW) {
        gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
        gl.bufferData(gl.ARRAY_BUFFER, data, usage);
        this.count = data.length / stride;
      },
    };
  }
  return { program, mesh };
}
