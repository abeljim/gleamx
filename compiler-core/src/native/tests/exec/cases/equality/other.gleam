pub type Remote {
  Near
  Far(Int, String)
}

pub opaque type Secret {
  Secret(value: Int, label: String)
}

pub fn make(n: Int) -> Remote {
  Far(n, "made")
}

pub fn secret(n: Int) -> Secret {
  Secret(n, "secret")
}
