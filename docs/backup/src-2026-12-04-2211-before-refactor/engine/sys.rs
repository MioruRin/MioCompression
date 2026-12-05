//! 硬件能力探测：核心拓扑、SIMD 指令集、CPU 型号。
//! 这些信息既用于 UI 展示，也用于为算法选择合理的默认并行度。

#[derive(Clone, Debug, Default)]
pub struct HwInfo {
    pub logical: usize,
    pub physical: usize,
    pub model: String,
    pub features: Vec<(&'static str, bool)>,
}

impl HwInfo {
    /// 硬件加速能力的一句话摘要（用于 UI 徽标）。
    pub fn accel_summary(&self) -> String {
        let mut v = Vec::new();
        if self.has("AVX-512F") {
            v.push("AVX-512");
        } else if self.has("AVX2") {
            v.push("AVX2");
        }
        if self.has("PCLMULQDQ") {
            v.push("PCLMUL");
        }
        if v.is_empty() {
            "BASELINE".to_string()
        } else {
            v.join(" · ")
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.features.iter().any(|(n, on)| *n == name && *on)
    }
}

#[cfg(target_arch = "x86_64")]
fn cpu_features() -> Vec<(&'static str, bool)> {
    let f = |name: &'static str, present: bool| (name, present);
    vec![
        f("SSE4.2", is_x86_feature_detected!("sse4.2")),
        f("PCLMULQDQ", is_x86_feature_detected!("pclmulqdq")),
        f("AVX2", is_x86_feature_detected!("avx2")),
        f("BMI2", is_x86_feature_detected!("bmi2")),
        f("FMA", is_x86_feature_detected!("fma")),
        f("AVX-512F", is_x86_feature_detected!("avx512f")),
        f("AVX-512BW", is_x86_feature_detected!("avx512bw")),
        f("AVX-512VNNI", is_x86_feature_detected!("avx512vnni")),
    ]
}

#[cfg(not(target_arch = "x86_64"))]
fn cpu_features() -> Vec<(&'static str, bool)> {
    vec![("NEON", cfg!(target_feature = "neon"))]
}

/// 通过 CPUID 扩展叶 0x8000_0002..4 读取 CPU 商品名。
/// 相比调用外部命令（reg/wmic），这不需要子进程、不受安全策略限制，且耗时在纳秒级。
#[cfg(target_arch = "x86_64")]
fn cpu_model() -> String {
    use std::arch::x86_64::__cpuid;
    {
        let max = __cpuid(0x8000_0000).eax;
        if max < 0x8000_0004 {
            return fallback_model();
        }
        let mut buf = [0u8; 48];
        for (i, leaf) in [0x8000_0002u32, 0x8000_0003, 0x8000_0004]
            .into_iter()
            .enumerate()
        {
            let r = __cpuid(leaf);
            buf[i * 16..i * 16 + 4].copy_from_slice(&r.eax.to_le_bytes());
            buf[i * 16 + 4..i * 16 + 8].copy_from_slice(&r.ebx.to_le_bytes());
            buf[i * 16 + 8..i * 16 + 12].copy_from_slice(&r.ecx.to_le_bytes());
            buf[i * 16 + 12..i * 16 + 16].copy_from_slice(&r.edx.to_le_bytes());
        }
        let s = String::from_utf8_lossy(&buf);
        let clean = s
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim_matches('\0')
            .trim()
            .to_string();
        if clean.is_empty() {
            fallback_model()
        } else {
            clean
        }
    }
}

#[cfg(not(target_arch = "x86_64"))]
fn cpu_model() -> String {
    fallback_model()
}

fn fallback_model() -> String {
    std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "Unknown CPU".into())
}

pub fn detect() -> HwInfo {
    HwInfo {
        logical: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        physical: num_cpus::get_physical(),
        model: cpu_model(),
        features: cpu_features(),
    }
}

/// 推荐的并行度：物理核优先（超线程对压缩收益有限，避免线程超额）
pub fn recommended_threads() -> usize {
    num_cpus::get_physical().max(1)
}
