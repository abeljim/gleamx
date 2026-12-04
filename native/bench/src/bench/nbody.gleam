//// The n-body simulation of the Computer Language Benchmarks Game, with
//// immutable records of Floats rebuilt at every step.

import gleam/float
import gleam/io
import gleam/list

type Body {
  Body(
    x: Float,
    y: Float,
    z: Float,
    vx: Float,
    vy: Float,
    vz: Float,
    mass: Float,
  )
}

const pi = 3.141592653589793

const days_per_year = 365.24

fn solar_mass() -> Float {
  4.0 *. pi *. pi
}

fn planet(
  x: Float,
  y: Float,
  z: Float,
  vx: Float,
  vy: Float,
  vz: Float,
  mass: Float,
) -> Body {
  Body(
    x,
    y,
    z,
    vx *. days_per_year,
    vy *. days_per_year,
    vz *. days_per_year,
    mass *. solar_mass(),
  )
}

fn bodies() -> List(Body) {
  let planets = [
    // Jupiter
    planet(
      4.8414314424647209,
      -1.16032004402742839,
      -1.03622044471123109e-1,
      1.66007664274403694e-3,
      7.69901118419740425e-3,
      -6.90460016972063023e-5,
      9.54791938424326609e-4,
    ),
    // Saturn
    planet(
      8.34336671824457987,
      4.12479856412430479,
      -4.03523417114321381e-1,
      -2.76742510726862411e-3,
      4.99852801234917238e-3,
      2.30417297573763929e-5,
      2.85885980666130812e-4,
    ),
    // Uranus
    planet(
      1.2894369562139131e1,
      -1.51111514016986312e1,
      -2.23307578892655734e-1,
      2.96460137564761618e-3,
      2.3784717395948095e-3,
      -2.96589568540237556e-5,
      4.36624404335156298e-5,
    ),
    // Neptune
    planet(
      1.53796971148509165e1,
      -2.59193146099879641e1,
      1.79258772950371181e-1,
      2.68067772490389322e-3,
      1.62824170038242295e-3,
      -9.5159225451971587e-5,
      5.15138902046611451e-5,
    ),
  ]
  // The sun moves so that the total momentum is zero.
  let #(px, py, pz) =
    list.fold(planets, #(0.0, 0.0, 0.0), fn(p, b) {
      #(p.0 +. b.vx *. b.mass, p.1 +. b.vy *. b.mass, p.2 +. b.vz *. b.mass)
    })
  let mass = solar_mass()
  let sun =
    Body(
      0.0,
      0.0,
      0.0,
      0.0 -. px /. mass,
      0.0 -. py /. mass,
      0.0 -. pz /. mass,
      mass,
    )
  [sun, ..planets]
}

fn square_root(x: Float) -> Float {
  let assert Ok(root) = float.square_root(x)
  root
}

/// `b` and `o` attract each other for `dt`.
fn interact(b: Body, o: Body, dt: Float) -> #(Body, Body) {
  let dx = b.x -. o.x
  let dy = b.y -. o.y
  let dz = b.z -. o.z
  let distance2 = dx *. dx +. dy *. dy +. dz *. dz
  let magnitude = dt /. { distance2 *. square_root(distance2) }
  let b_factor = o.mass *. magnitude
  let o_factor = b.mass *. magnitude
  #(
    Body(
      ..b,
      vx: b.vx -. dx *. b_factor,
      vy: b.vy -. dy *. b_factor,
      vz: b.vz -. dz *. b_factor,
    ),
    Body(
      ..o,
      vx: o.vx +. dx *. o_factor,
      vy: o.vy +. dy *. o_factor,
      vz: o.vz +. dz *. o_factor,
    ),
  )
}

/// `b` interacts with each of `others`; returns `b` and the others updated.
fn interact_all(
  b: Body,
  others: List(Body),
  dt: Float,
  done: List(Body),
) -> #(Body, List(Body)) {
  case others {
    [] -> #(b, list.reverse(done))
    [o, ..rest] -> {
      let #(b, o) = interact(b, o, dt)
      interact_all(b, rest, dt, [o, ..done])
    }
  }
}

fn update_velocities(bodies: List(Body), dt: Float) -> List(Body) {
  case bodies {
    [] -> []
    [b, ..rest] -> {
      let #(b, rest) = interact_all(b, rest, dt, [])
      [b, ..update_velocities(rest, dt)]
    }
  }
}

fn move(b: Body, dt: Float) -> Body {
  Body(..b, x: b.x +. dt *. b.vx, y: b.y +. dt *. b.vy, z: b.z +. dt *. b.vz)
}

fn advance(bodies: List(Body), dt: Float, steps: Int) -> List(Body) {
  case steps {
    0 -> bodies
    _ -> {
      let bodies =
        update_velocities(bodies, dt)
        |> list.map(move(_, dt))
      advance(bodies, dt, steps - 1)
    }
  }
}

fn energy(bodies: List(Body), acc: Float) -> Float {
  case bodies {
    [] -> acc
    [b, ..rest] -> {
      let kinetic =
        0.5 *. b.mass *. { b.vx *. b.vx +. b.vy *. b.vy +. b.vz *. b.vz }
      let potential =
        list.fold(rest, 0.0, fn(sum, o) {
          let dx = b.x -. o.x
          let dy = b.y -. o.y
          let dz = b.z -. o.z
          sum
          +. b.mass
          *. o.mass
          /. square_root(dx *. dx +. dy *. dy +. dz *. dz)
        })
      energy(rest, acc +. kinetic -. potential)
    }
  }
}

pub fn main() {
  let bodies = bodies()
  let before = energy(bodies, 0.0)
  let after = energy(advance(bodies, 0.01, 200_000), 0.0)
  io.println(float.to_string(before) <> " " <> float.to_string(after))
}
