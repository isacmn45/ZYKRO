//! Revisión del equipo antes de instalar. Solo lee: no cambia nada.

use std::path::Path;

/// Espacio libre que hace falta para las herramientas, la compilación y Android.
const ESPACIO_GB: u64 = 8;

#[derive(Clone, Copy, PartialEq)]
pub enum Estado {
    Bien,
    /// Se puede instalar, pero conviene saberlo.
    Aviso,
    /// Con esto ZYKRO no puede funcionar.
    Mal,
}

pub struct Punto {
    pub estado: Estado,
    pub nombre: &'static str,
    pub detalle: String,
}

pub fn revisar() -> Vec<Punto> {
    vec![procesador(), sistema(), grafica(), binder(), espacio()]
}

fn punto(estado: Estado, nombre: &'static str, detalle: impl Into<String>) -> Punto {
    Punto { estado, nombre, detalle: detalle.into() }
}

fn procesador() -> Punto {
    if std::env::consts::ARCH == "x86_64" {
        punto(Estado::Bien, "Procesador", "Intel o AMD de 64 bits")
    } else {
        punto(Estado::Mal, "Procesador", "ZYKRO necesita Intel o AMD de 64 bits")
    }
}

fn valor(os_release: &str, clave: &str) -> String {
    os_release
        .lines()
        .find_map(|l| l.strip_prefix(clave)?.strip_prefix('='))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_default()
}

fn sistema() -> Punto {
    let datos = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    distribucion(&datos)
}

fn distribucion(os_release: &str) -> Punto {
    let nombre = valor(os_release, "PRETTY_NAME");
    let familias = format!("{} {}", valor(os_release, "ID"), valor(os_release, "ID_LIKE"));
    if familias.split_whitespace().any(|f| ["arch", "debian", "ubuntu", "fedora"].contains(&f)) {
        punto(Estado::Bien, "Sistema", nombre)
    } else {
        punto(Estado::Mal, "Sistema", format!("{nombre}: solo Arch, Ubuntu, Debian o Fedora"))
    }
}

/// Los controladores de las gráficas del equipo (`i915`, `amdgpu`, `nvidia`…).
fn controladores() -> Vec<String> {
    let Ok(tarjetas) = std::fs::read_dir("/sys/class/drm") else { return Vec::new() };
    tarjetas
        .flatten()
        .filter(|t| t.file_name().to_string_lossy().strip_prefix("card").is_some_and(|n| n.parse::<u32>().is_ok()))
        .filter_map(|t| std::fs::read_link(t.path().join("device/driver")).ok())
        .filter_map(|d| Some(d.file_name()?.to_string_lossy().into_owned()))
        .collect()
}

fn grafica() -> Punto {
    de_graficas(&controladores())
}

fn de_graficas(controladores: &[String]) -> Punto {
    let hay = |nombre: &str| controladores.iter().any(|c| c == nombre);
    if hay("i915") || hay("xe") {
        punto(Estado::Bien, "Gráfica", "Intel")
    } else if hay("amdgpu") || hay("radeon") {
        punto(Estado::Aviso, "Gráfica", "AMD: funciona, la fluidez aún se está probando")
    } else if hay("nvidia") {
        punto(Estado::Mal, "Gráfica", "NVIDIA con su controlador todavía no es compatible")
    } else {
        punto(Estado::Aviso, "Gráfica", "No reconocida: puede que la imagen no se vea")
    }
}

fn binder() -> Punto {
    let en_kernel = std::fs::read_to_string("/proc/filesystems").is_ok_and(|s| s.split_whitespace().any(|f| f == "binder"));
    let como_modulo = || std::process::Command::new("modinfo").arg("binder_linux").output().is_ok_and(|s| s.status.success());
    if en_kernel || Path::new("/dev/binderfs").exists() || como_modulo() {
        punto(Estado::Bien, "Soporte para Android", "El sistema lo incluye")
    } else {
        // En Ubuntu puede llegar con un paquete que instala el instalador.
        punto(Estado::Aviso, "Soporte para Android", "No se encontró «binder»: puede hacer falta otro kernel")
    }
}

fn espacio() -> Punto {
    let casa = std::env::var_os("HOME").unwrap_or_else(|| "/".into());
    let libre = nix::sys::statvfs::statvfs(Path::new(&casa))
        .map(|s| s.blocks_available() as u64 * s.fragment_size() as u64 / 1_000_000_000)
        .unwrap_or(0);
    if libre >= ESPACIO_GB {
        punto(Estado::Bien, "Espacio", format!("{libre} GB libres"))
    } else {
        punto(Estado::Mal, "Espacio", format!("{libre} GB libres: hacen falta {ESPACIO_GB}"))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reconoce_la_distribucion() {
        assert!(distribucion("ID=cachyos\nID_LIKE=arch\nPRETTY_NAME=\"CachyOS\"\n").estado == Estado::Bien);
        assert!(distribucion("ID=nixos\nPRETTY_NAME=NixOS\n").estado == Estado::Mal);
    }

    #[test]
    fn la_grafica_intel_gana_a_la_dedicada() {
        let con = |c: &[&str]| de_graficas(&c.iter().map(|c| c.to_string()).collect::<Vec<_>>()).estado;
        assert!(con(&["i915", "nvidia"]) == Estado::Bien);
        assert!(con(&["amdgpu"]) == Estado::Aviso);
        assert!(con(&["nvidia"]) == Estado::Mal);
    }
}
