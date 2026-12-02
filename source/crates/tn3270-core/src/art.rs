//! Arte ASCII partilhada: o dinossauro do "Sobre" e do `--help`.

/// Dinossauro original (ASCII puro, funciona em qualquer consola).
pub const DINO: &str = r"                 .--------.
                /  (o)     \
               |      ,vvvvv'
        __     |     /=<
       /  \____/     \___
      /               __/
     <___   ____   __/
         | |    | |
         |_|_   |_|_";

/// Criador da aplicação.
pub const AUTHOR: &str = "Eduardo Silva";

pub fn dino_lines() -> Vec<&'static str> {
    DINO.lines().collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn dino_is_small_ascii() {
        let lines = super::dino_lines();
        assert!(lines.len() <= 10);
        assert!(lines.iter().all(|l| l.is_ascii() && l.chars().count() <= 40));
    }
}
