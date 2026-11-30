//! Kaze OS "en vivo": arrancado desde el USB, sin instalar todavía.
//!
//! La ISO de Kaze OS trae el archivo `/usr/share/kaze/vivo`. Con él no se entra
//! en el escritorio: solo sale el instalador (`crate::instalador`), a pantalla
//! completa, hasta que Kaze OS esté instalado.
//!
//! Para probarlo sin la ISO: `KAZE_VIVO=1`.

/// ¿Estamos en la ISO en vivo?
pub fn en_vivo() -> bool {
    std::env::var_os("KAZE_VIVO").is_some() || std::path::Path::new("/usr/share/kaze/vivo").exists()
}
