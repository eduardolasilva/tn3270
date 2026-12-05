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

/// Repositório Git do projeto.
pub const REPO_URL: &str = "https://github.com/eduardolasilva/tn3270";

/// Página do projeto no SourceForge.
pub const SOURCEFORGE_URL: &str = "https://sourceforge.net/projects/tn3270/";

/// Ligações mostradas por baixo de "Criado por …" em todas as versões.
pub const LINKS: [&str; 2] = [REPO_URL, SOURCEFORGE_URL];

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
