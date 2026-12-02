//! Modos de rendimiento. Cada uno cambia cosas reales del sistema:
//! - Perfil de energía (power-profiles-daemon): cuánto puede gastar el procesador, el ventilador
//!   y los límites de potencia de la placa.
//! - CPU para Android: núcleos y prioridad del contenedor (`docker update`, en caliente).
//! - GPU, solo en Ultra: frecuencia mínima al máximo (Intel) o nivel «high» (AMD), para que no baje
//!   de velocidad en pleno juego.
//! - Límite de energía (Intel), en Rendimiento y Ultra con el cargador conectado: sube el límite
//!   sostenido al máximo que declara la placa. Muchas laptops lo dejan muy abajo y el procesador va
//!   frenado: en una Dell con i7-1185G7, de 14 a 28 W el núcleo de Free Fire pasó de 3.6 a 4.2 GHz.
//!
//! La GPU y el límite de energía necesitan los permisos que deja `./instalar.sh` (reglas udev, ver
//! instalacion/sistema.sh): ZYKRO no pide contraseña.
//!
//! Al cerrar ZYKRO se deja todo como estaba (`restaurar`).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::android::CONTENEDOR;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub enum Modo {
    Ahorro,
    #[default]
    Equilibrado,
    Rendimiento,
    Ultra,
}

impl Modo {
    pub const TODOS: [Modo; 4] = [Modo::Ahorro, Modo::Equilibrado, Modo::Rendimiento, Modo::Ultra];

    pub fn nombre(self) -> &'static str {
        match self {
            Modo::Ahorro => "Ahorro de energía",
            Modo::Equilibrado => "Equilibrado",
            Modo::Rendimiento => "Rendimiento",
            Modo::Ultra => "Ultra rendimiento",
        }
    }

    pub fn descripcion(self) -> &'static str {
        match self {
            Modo::Ahorro => "Menos calor y más batería. Android usa la mitad de los núcleos.",
            Modo::Equilibrado => "Lo normal, pero la GPU no baja de la mitad de su velocidad (evita tirones).",
            Modo::Rendimiento => "CPU y ventilador más fuertes, Android con prioridad, GPU a 3/4 como mínimo y, con cargador, el límite de energía al máximo.",
            Modo::Ultra => "Todo al máximo: además la GPU no baja nunca de velocidad (en laptops puede quitarle energía al procesador).",
        }
    }

    fn perfil(self) -> &'static str {
        match self {
            Modo::Ahorro => "power-saver",
            Modo::Equilibrado => "balanced",
            Modo::Rendimiento | Modo::Ultra => "performance",
        }
    }

    /// Peso de CPU del contenedor frente a otros programas (1024 es lo normal).
    fn prioridad(self) -> u32 {
        match self {
            Modo::Ahorro => 512,
            Modo::Equilibrado => 1024,
            Modo::Rendimiento => 2048,
            Modo::Ultra => 4096,
        }
    }

    fn sube_energia(self) -> bool {
        matches!(self, Modo::Rendimiento | Modo::Ultra)
    }

    fn nucleos(self) -> usize {
        let total = nucleos_totales();
        match self {
            Modo::Ahorro => (total / 2).max(2),
            _ => total,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// GPU
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub enum Fabricante {
    Intel,
    Amd,
    Nvidia,
    Otro,
}

/// La GPU con la que dibuja Android (la de /dev/dri/renderD128).
#[derive(Clone)]
pub struct Gpu {
    pub nombre: String,
    pub fabricante: Fabricante,
    pub integrada: bool,
    /// /sys/class/drm/cardN
    pub tarjeta: PathBuf,
}

/// Archivo que fija la velocidad mínima de la GPU.
struct ControlGpu {
    archivo: PathBuf,
    tipo: TipoGpu,
}

enum TipoGpu {
    /// Velocidades en MHz: la mínima del sistema y la máxima.
    Intel { minima: u32, maxima: u32 },
    /// `power_dpm_force_performance_level`: "high" o "auto".
    Amd,
}

impl ControlGpu {
    /// Qué escribir con cada modo. En Intel, con la velocidad que el sistema elige sola, Free Fire
    /// tardaba de 6 a 29 ms por cuadro (la GPU saltaba entre 100 y 650 MHz) y se veía a tirones aunque
    /// marcara 60 FPS; con un mínimo de 600 MHz o más, cada cuadro llega a los 16–17 ms. Sin trabajo la
    /// GPU igual se apaga (RC6), así que el mínimo casi no gasta en reposo.
    fn valor(&self, modo: Modo) -> String {
        match self.tipo {
            TipoGpu::Intel { minima, maxima } => {
                let piso = match modo {
                    Modo::Ahorro => minima,
                    Modo::Equilibrado => maxima / 2,
                    Modo::Rendimiento => maxima * 3 / 4,
                    Modo::Ultra => maxima,
                };
                piso.max(minima).to_string()
            }
            TipoGpu::Amd => if modo == Modo::Ultra { "high" } else { "auto" }.into(),
        }
    }

    /// Lo que el sistema tenía antes de ZYKRO.
    fn normal(&self) -> String {
        match self.tipo {
            TipoGpu::Intel { minima, .. } => minima.to_string(),
            TipoGpu::Amd => "auto".into(),
        }
    }

    /// El modo cambia la velocidad mínima (si no, se deja la del sistema).
    fn ajusta(&self, modo: Modo) -> bool {
        self.valor(modo) != self.normal()
    }
}

pub fn gpu() -> Option<Gpu> {
    static GPU: OnceLock<Option<Gpu>> = OnceLock::new();
    GPU.get_or_init(detectar_gpu).clone()
}

fn detectar_gpu() -> Option<Gpu> {
    let dispositivo = std::fs::canonicalize("/sys/class/drm/renderD128/device").ok()?;
    let tarjeta = std::fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("card") && !n.contains('-')))
        .find(|p| std::fs::canonicalize(p.join("device")).ok().as_ref() == Some(&dispositivo))?;
    let leer = |nombre: &str| std::fs::read_to_string(dispositivo.join(nombre)).unwrap_or_default().trim().to_string();
    let fabricante = match leer("vendor").as_str() {
        "0x8086" => Fabricante::Intel,
        "0x1002" => Fabricante::Amd,
        "0x10de" => Fabricante::Nvidia,
        _ => Fabricante::Otro,
    };
    let direccion = dispositivo.file_name()?.to_str()?.to_string();
    let integrada = match fabricante {
        // La integrada de Intel siempre está en 00:02.0; las Arc van en otra ranura.
        Fabricante::Intel => direccion.ends_with("00:02.0"),
        // Las AMD integradas (APU) reservan poca VRAM.
        Fabricante::Amd => leer("mem_info_vram_total").parse::<u64>().map_or(false, |v| v < 1 << 30),
        _ => false,
    };
    let nombre = Command::new("lspci")
        .args(["-mm", "-s", &direccion])
        .output()
        .ok()
        .and_then(|s| String::from_utf8(s.stdout).ok())
        .and_then(|s| s.split('"').nth(5).map(String::from))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| match fabricante {
            Fabricante::Intel => "Intel".into(),
            Fabricante::Amd => "AMD Radeon".into(),
            Fabricante::Nvidia => "NVIDIA".into(),
            Fabricante::Otro => "Desconocida".into(),
        });
    Some(Gpu { nombre, fabricante, integrada, tarjeta })
}

/// Todas las GPU que puede usar Android: su nodo (/dev/dri/renderD…) y su nombre.
pub fn gpus() -> Vec<(String, String)> {
    let mut lista: Vec<(String, String)> = std::fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let nodo = e.file_name().to_str()?.to_string();
            if !nodo.starts_with("renderD") {
                return None;
            }
            let direccion = std::fs::canonicalize(e.path().join("device")).ok()?.file_name()?.to_str()?.to_string();
            let nombre = Command::new("lspci")
                .args(["-mm", "-s", &direccion])
                .output()
                .ok()
                .and_then(|s| String::from_utf8(s.stdout).ok())
                .and_then(|s| s.split('"').nth(5).map(String::from))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| direccion.clone());
            Some((format!("/dev/dri/{nodo}"), nombre))
        })
        .collect();
    lista.sort();
    lista
}

fn control_gpu() -> Option<ControlGpu> {
    let g = gpu()?;
    let leer = |p: &Path| std::fs::read_to_string(p).ok().and_then(|s| s.trim().parse::<u32>().ok());
    match g.fabricante {
        Fabricante::Intel => {
            // i915 (Iris, UHD, Arc antiguas) o xe (Arc nuevas).
            let i915 = g.tarjeta.join("gt_min_freq_mhz");
            if i915.exists() {
                let (minima, maxima) = (leer(&g.tarjeta.join("gt_RPn_freq_mhz"))?, leer(&g.tarjeta.join("gt_RP0_freq_mhz"))?);
                return Some(ControlGpu { archivo: i915, tipo: TipoGpu::Intel { minima, maxima } });
            }
            let xe = g.tarjeta.join("device/tile0/gt0/freq0");
            let (minima, maxima) = (leer(&xe.join("rpn_freq"))?, leer(&xe.join("rp0_freq"))?);
            Some(ControlGpu { archivo: xe.join("min_freq"), tipo: TipoGpu::Intel { minima, maxima } })
        }
        Fabricante::Amd => {
            let archivo = g.tarjeta.join("device/power_dpm_force_performance_level");
            archivo.exists().then_some(ControlGpu { archivo, tipo: TipoGpu::Amd })
        }
        // NVIDIA: lo maneja su driver propietario; no se toca.
        _ => None,
    }
}

/// El modo ajusta la velocidad de la GPU (Intel: todos menos Ahorro; AMD: solo Ultra).
pub fn gpu_ajustable(modo: Modo) -> bool {
    control_gpu().is_some_and(|c| c.ajusta(modo))
}

/// ZYKRO ya puede ajustar la GPU sin contraseña.
pub fn gpu_permitida() -> bool {
    control_gpu().is_some_and(|c| escribible(&c.archivo))
}

fn escribible(ruta: &Path) -> bool {
    let Ok(c) = std::ffi::CString::new(ruta.as_os_str().as_encoded_bytes()) else { return false };
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

// ---------------------------------------------------------------------------------------------
// Límite de energía (Intel RAPL)
// ---------------------------------------------------------------------------------------------

/// El límite sostenido que pone el firmware (interfaz MMIO). Manda el más bajo, y en las laptops
/// suele ser este.
const ENERGIA: &str = "/sys/class/powercap/intel-rapl-mmio:0";

struct ControlEnergia {
    archivo: PathBuf,
    /// El máximo que declara la placa, en µW.
    maximo: u64,
}

fn leer_numero(ruta: &Path) -> Option<u64> {
    std::fs::read_to_string(ruta).ok()?.trim().parse().ok()
}

fn control_energia() -> Option<ControlEnergia> {
    let carpeta = Path::new(ENERGIA);
    if std::fs::read_to_string(carpeta.join("constraint_0_name")).ok()?.trim() != "long_term" {
        return None;
    }
    let maximo = leer_numero(&carpeta.join("constraint_0_max_power_uw")).filter(|m| *m > 0)?;
    let archivo = carpeta.join("constraint_0_power_limit_uw");
    archivo.exists().then_some(ControlEnergia { archivo, maximo })
}

/// Con `subir`, pone el máximo y anota en `memoria` lo que había; sin él, devuelve lo anotado. La
/// anotación vale solo para este arranque de la laptop (al reiniciar, el firmware repone su límite) y
/// sobrevive a que ZYKRO se cierre mal: la siguiente vez se devuelve igual.
fn ajustar_energia(c: &ControlEnergia, memoria: &Path, arranque: &str, subir: bool) -> std::io::Result<()> {
    if subir {
        let actual = leer_numero(&c.archivo).ok_or_else(|| std::io::Error::other("no se pudo leer el límite"))?;
        if actual < c.maximo {
            if let Some(carpeta) = memoria.parent() {
                std::fs::create_dir_all(carpeta)?;
            }
            std::fs::write(memoria, format!("{arranque} {actual}\n"))?;
            std::fs::write(&c.archivo, c.maximo.to_string())?;
        }
    } else if let Ok(texto) = std::fs::read_to_string(memoria) {
        let anotado = texto.trim().split_once(' ').filter(|(a, _)| *a == arranque).and_then(|(_, v)| v.parse::<u64>().ok());
        if let Some(original) = anotado {
            std::fs::write(&c.archivo, original.to_string())?;
        }
        std::fs::remove_file(memoria)?;
    }
    Ok(())
}

/// Con batería no se sube: se gastaría mucho más rápido.
fn con_bateria() -> bool {
    std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().any(|e| {
        let leer = |n: &str| std::fs::read_to_string(e.path().join(n)).unwrap_or_default().trim().to_string();
        // Las de «Device» son de mouse, teclados, etc.
        leer("type") == "Battery" && leer("scope") != "Device" && leer("status") == "Discharging"
    })
}

/// Pone el límite de energía que toca con ese modo (`None` = el del sistema).
fn poner_energia(modo: Option<Modo>) -> bool {
    let Some(c) = control_energia() else { return true };
    if !escribible(&c.archivo) {
        return false;
    }
    let Some(home) = std::env::var_os("HOME") else { return false };
    let memoria = PathBuf::from(home).join(".cache/zykro/energia");
    let arranque = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default();
    let subir = modo.is_some_and(Modo::sube_energia) && !con_bateria();
    ajustar_energia(&c, &memoria, arranque.trim(), subir).is_ok()
}

// ---------------------------------------------------------------------------------------------
// Permisos
// ---------------------------------------------------------------------------------------------

fn falta_gpu(modo: Modo) -> bool {
    gpu_ajustable(modo) && !gpu_permitida()
}

fn falta_energia(modo: Modo) -> bool {
    modo.sube_energia() && control_energia().is_some_and(|c| !escribible(&c.archivo))
}

/// A este modo le falta permiso para algo de lo que hace.
pub fn falta_permiso(modo: Modo) -> bool {
    falta_gpu(modo) || falta_energia(modo)
}

// ---------------------------------------------------------------------------------------------
// Aplicar y restaurar
// ---------------------------------------------------------------------------------------------

/// Perfil de energía que había antes de que ZYKRO lo cambiara (para devolverlo al cerrar).
static PERFIL_ANTERIOR: OnceLock<Option<String>> = OnceLock::new();

fn perfil_actual() -> Option<String> {
    let salida = Command::new("powerprofilesctl").arg("get").output().ok()?;
    salida.status.success().then(|| String::from_utf8_lossy(&salida.stdout).trim().to_string())
}

fn poner_perfil(perfil: &str) -> bool {
    Command::new("powerprofilesctl").args(["set", perfil]).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

fn cpu_android(nucleos: usize, prioridad: u32) -> bool {
    Command::new("docker")
        .args(["update", "--cpus", &nucleos.to_string(), "--cpu-shares", &prioridad.to_string(), CONTENEDOR])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn poner_gpu(modo: Option<Modo>) -> bool {
    let Some(c) = control_gpu() else { return false };
    std::fs::write(&c.archivo, modo.map_or_else(|| c.normal(), |m| c.valor(m))).is_ok()
}

/// Los núcleos de la CPU de la laptop.
pub fn nucleos_totales() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4)
}

/// Aplica el modo; `nucleos` elige cuántos núcleos usa Android (`None` = los del modo). Devuelve un
/// aviso con lo que no se pudo hacer (vacío si salió todo).
pub fn aplicar(modo: Modo, nucleos: Option<usize>) -> Vec<&'static str> {
    PERFIL_ANTERIOR.get_or_init(perfil_actual);
    let mut fallos = Vec::new();
    if !poner_perfil(modo.perfil()) {
        fallos.push("no se pudo cambiar el perfil de energía (¿está power-profiles-daemon?)");
    }
    let nucleos = nucleos.map_or_else(|| modo.nucleos(), |n| n.clamp(1, nucleos_totales()));
    if !cpu_android(nucleos, modo.prioridad()) {
        fallos.push("no se pudo ajustar la CPU de Android");
    }
    if control_gpu().is_some() {
        if gpu_permitida() {
            poner_gpu(Some(modo));
        } else if modo == Modo::Ultra {
            fallos.push("falta el permiso para ajustar la GPU (vuelve a correr ./instalar.sh)");
        }
    }
    // Después del perfil de energía, para que no lo cambie encima.
    if !poner_energia(Some(modo)) {
        if falta_energia(modo) {
            fallos.push("falta el permiso para subir el límite de energía (vuelve a correr ./instalar.sh)");
        } else if modo.sube_energia() {
            fallos.push("no se pudo cambiar el límite de energía");
        }
    }
    fallos
}

/// Deja el sistema como estaba antes de abrir ZYKRO.
pub fn restaurar() {
    poner_energia(None);
    if let Some(Some(perfil)) = PERFIL_ANTERIOR.get() {
        poner_perfil(perfil);
    }
    cpu_android(Modo::Equilibrado.nucleos(), Modo::Equilibrado.prioridad());
    if gpu_permitida() {
        poner_gpu(None);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_limite_de_energia_sube_y_vuelve_al_que_habia() {
        let carpeta = std::env::temp_dir().join(format!("zykro-energia-{}", std::process::id()));
        std::fs::create_dir_all(&carpeta).unwrap();
        let c = ControlEnergia { archivo: carpeta.join("limite"), maximo: 28_000_000 };
        let memoria = carpeta.join("memoria");
        let limite = || leer_numero(&c.archivo).unwrap();
        std::fs::write(&c.archivo, "14000000\n").unwrap();
        ajustar_energia(&c, &memoria, "uno", true).unwrap();
        assert_eq!(limite(), 28_000_000);
        // Aplicarlo otra vez (o después de cerrarse mal) no olvida el original.
        ajustar_energia(&c, &memoria, "uno", true).unwrap();
        ajustar_energia(&c, &memoria, "uno", false).unwrap();
        assert_eq!(limite(), 14_000_000);
        assert!(!memoria.exists());
        // Sin nada anotado, no se toca lo que haya.
        std::fs::write(&c.archivo, "20000000").unwrap();
        ajustar_energia(&c, &memoria, "uno", false).unwrap();
        assert_eq!(limite(), 20_000_000);
        // Lo anotado en otro arranque ya no vale.
        ajustar_energia(&c, &memoria, "uno", true).unwrap();
        std::fs::write(&c.archivo, "15000000").unwrap();
        ajustar_energia(&c, &memoria, "dos", false).unwrap();
        assert_eq!(limite(), 15_000_000);
        assert!(!memoria.exists());
        std::fs::remove_dir_all(&carpeta).unwrap();
    }

    /// Muestra la GPU detectada y prueba un modo contra el sistema real (lo deja como estaba):
    /// `cargo test diagnostico -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn diagnostico() {
        let g = gpu().expect("sin GPU");
        println!("GPU: {} integrada={} tarjeta={}", g.nombre, g.integrada, g.tarjeta.display());
        let c = control_gpu();
        println!("permitida={} archivo={:?}", gpu_permitida(), c.as_ref().map(|c| &c.archivo));
        for modo in Modo::TODOS {
            println!("  {}: {:?}", modo.nombre(), c.as_ref().map(|c| c.valor(modo)));
        }
        let antes = perfil_actual();
        println!("perfil antes: {antes:?}");
        println!("aplicar Ahorro: {:?}", aplicar(Modo::Ahorro, None));
        let cpu = Command::new("docker").args(["inspect", "-f", "{{.HostConfig.NanoCpus}} {{.HostConfig.CpuShares}}", CONTENEDOR]).output().unwrap();
        println!("perfil ahora: {:?}, docker: {}", perfil_actual(), String::from_utf8_lossy(&cpu.stdout).trim());
        println!("aplicar Ultra: {:?}", aplicar(Modo::Ultra, None));
        restaurar();
        let cpu = Command::new("docker").args(["inspect", "-f", "{{.HostConfig.NanoCpus}} {{.HostConfig.CpuShares}}", CONTENEDOR]).output().unwrap();
        println!("restaurado: perfil {:?}, docker: {}", perfil_actual(), String::from_utf8_lossy(&cpu.stdout).trim());
    }
}
