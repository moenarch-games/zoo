import { MeshStandardMaterial } from "three"

// The park's own ground in the toy style: paving, service road, water, and the lawn and meadow over
// asset-tooling's grass (terrain-kit.ts). Their patterns are computed from park positions in the
// fragment shader, so they cost no download, run on across tiles and stay sharp near and calm far
// away. Colour comes from the tile (park-scene.ts), as for the textured ground.

export const PATTERN_SURFACES = ["paving", "plaza", "service", "water"] as const
export type PatternSurface = (typeof PATTERN_SURFACES)[number]

const NOISE = /* glsl */ `
float groundHash(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * .1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
float groundNoise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3. - 2. * f);
  return mix(
    mix(groundHash(i), groundHash(i + vec2(1., 0.)), f.x),
    mix(groundHash(i + vec2(0., 1.)), groundHash(i + vec2(1., 1.)), f.x), f.y);
}`

const SLABS = /* glsl */ `
// One slab: how far inside its rounded edge, and its own shade. Far away both fade out.
vec3 groundSlab(vec3 colour, vec2 p, vec2 size, float bond) {
  float row = floor(p.y / size.y);
  p.x += bond * size.x * mod(row, 2.);
  vec2 id = vec2(floor(p.x / size.x), row);
  vec2 inside = size * .5 - abs(p - (id + .5) * size);
  float corner = .035;
  vec2 q = max(vec2(corner) - inside, 0.);
  float edge = min(min(inside.x, inside.y), corner - length(q));
  float blur = max(fwidth(p.x), fwidth(p.y));
  float near = 1. - smoothstep(.05, .16, blur);
  float slab = smoothstep(.006, .006 + max(blur, .008), edge);
  float shade = (groundHash(id + 3.7) - .5) * .13;
  // A light upper edge and a dark joint give the slab its thickness.
  float rim = (1. - smoothstep(.012, .03, edge)) * slab;
  vec3 stone = colour * (1. + shade * near + rim * .07 * near);
  return mix(mix(colour * .97, colour * .74, near), stone, slab);
}`

const PATTERNS: Record<PatternSurface, string> = {
  paving: /* glsl */ `
  diffuseColor.rgb = groundSlab(diffuseColor.rgb, vGround, vec2(1. / 3., .25), .5);`,
  // Entrances and the pads under facilities: square slabs, laid diagonally.
  plaza: /* glsl */ `
  diffuseColor.rgb = groundSlab(diffuseColor.rgb, mat2(.70711, -.70711, .70711, .70711) * vGround, vec2(.35355), 0.);`,
  service: /* glsl */ `
  float grit = 1. - smoothstep(.02, .08, fwidth(vGround.x) + fwidth(vGround.y));
  diffuseColor.rgb *= 1. + (groundHash(floor(vGround * 42.)) - .5) * .16 * grit + (groundNoise(vGround * 1.7) - .5) * .1;`,
  water: /* glsl */ `
  vec2 p = vGround;
  // How far from the bank: vBank says which of the tile's edges are land.
  vec4 far = mix(vec4(1.), vec4(vPlace.y, 1. - vPlace.x, 1. - vPlace.y, vPlace.x), vBank);
  float bank = min(min(far.x, far.y), min(far.z, far.w));
  float wash = .02 * sin(p.x * 9. + groundTime * 1.3) + .02 * sin(p.y * 11. - groundTime * 1.1);
  float shallow = exp(-bank * 3.2);
  diffuseColor.rgb = mix(diffuseColor.rgb, diffuseColor.rgb * .72 + vec3(.24, .3, .27), shallow * .8);
  // Slow bands of light, and short glints where two of them cross.
  float swell = sin(p.x * 3.1 + sin(p.y * 2.3 + groundTime * .5) * 1.5 + groundTime * .6);
  float cross = sin(p.y * 4.7 + sin(p.x * 3.4 - groundTime * .4) * 1.4 - groundTime * .5);
  float calm = 1. - smoothstep(.04, .2, fwidth(p.x) + fwidth(p.y));
  diffuseColor.rgb *= 1. + .05 * swell;
  float glint = smoothstep(.83, .93, swell * cross) * calm;
  float foam = 1. - smoothstep(.05, .1, bank + wash);
  diffuseColor.rgb = mix(diffuseColor.rgb, vec3(.93, .98, 1.), max(glint * .4, foam * .65));`,
}

export type GroundClock = { value: number }

/** Adds a pattern to a material: `vGround` is the park position, `groundTime` the park's clock. */
function patterned(
  material: MeshStandardMaterial,
  key: string,
  parts: { pars: string; body: string; bank?: boolean; clock?: GroundClock },
) {
  const before = material.onBeforeCompile.bind(material)
  material.onBeforeCompile = (shader, renderer) => {
    before(shader, renderer)
    const varyings = `varying vec2 vGround;${parts.bank ? " varying vec4 vBank; varying vec2 vPlace;" : ""}`
    if (parts.clock) {
      shader.uniforms.groundTime = parts.clock
    }
    shader.vertexShader = shader.vertexShader
      .replace(
        "#include <common>",
        `#include <common>
        ${varyings}
        ${parts.bank ? "attribute vec4 bank; attribute vec2 place;" : ""}`,
      )
      .replace(
        "#include <begin_vertex>",
        `#include <begin_vertex>
        vGround = position.xz;
        ${parts.bank ? "vBank = bank; vPlace = place;" : ""}`,
      )
    shader.fragmentShader = shader.fragmentShader
      .replace(
        "#include <common>",
        `#include <common>
        ${varyings}
        ${parts.clock ? "uniform float groundTime;" : ""}
        ${parts.pars}`,
      )
      .replace("#include <color_fragment>", `#include <color_fragment>\n${parts.body}`)
  }
  material.customProgramCacheKey = () => key
  return material
}

export function patternMaterial(surface: PatternSurface, clock: GroundClock): MeshStandardMaterial {
  const water = surface === "water"
  return patterned(
    new MeshStandardMaterial({
      vertexColors: true,
      roughness: water ? 0.35 : 0.9,
      metalness: 0,
    }),
    `zoo-ground-${surface}`,
    {
      pars: `${NOISE}\n${SLABS}`,
      body: PATTERNS[surface],
      ...(water ? { bank: true, clock } : {}),
    },
  )
}

/**
 * Large soft patches of lighter, drier and darker green over a grass material; outside the park
 * also small flowers, which fade out before they would flicker.
 */
export function variedGrass(
  material: MeshStandardMaterial,
  key: string,
  { strength, flowers }: { strength: number; flowers: boolean },
) {
  return patterned(material, key, {
    pars: NOISE,
    body: /* glsl */ `
    float patches = groundNoise(vGround * .23) * .65 + groundNoise(vGround * .71 + 9.) * .35 - .5;
    diffuseColor.rgb *= 1. + patches * ${strength.toFixed(2)} * vec3(1.15, .9, .5);
    ${
      flowers
        ? /* glsl */ `
    vec2 bed = vGround * 3.1;
    vec2 plot = floor(bed);
    float pick = groundHash(plot);
    vec2 stem = plot + .25 + .5 * vec2(groundHash(plot + 5.1), groundHash(plot + 8.3));
    float grown = step(.93 - .22 * smoothstep(.55, .8, groundNoise(vGround * .31 + 4.)), pick);
    float size = fwidth(bed.x) + fwidth(bed.y);
    float petal = 1. - smoothstep(.085, .085 + max(size, .02), length(bed - stem));
    float seen = petal * grown * (1. - smoothstep(.2, .7, size));
    float kind = fract(pick * 57.);
    vec3 tint = kind < .45 ? vec3(.95, .95, .9) : (kind < .75 ? vec3(.95, .72, .12) : vec3(.86, .32, .45));
    diffuseColor.rgb = mix(diffuseColor.rgb, tint, seen);`
        : ""
    }`,
  })
}
