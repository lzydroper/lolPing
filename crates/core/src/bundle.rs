use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;

use crate::config::{AppConfig, CustomSprayItem};
use crate::paths::{sanitize_stem, AppPaths};

const ZIP_LOCAL_HEADER_SIG: u32 = 0x0403_4B50;
const ZIP_CENTRAL_HEADER_SIG: u32 = 0x0201_4B50;
const ZIP_EOCD_SIG: u32 = 0x0605_4B50;
const ZIP_FLAG_UTF8: u16 = 1 << 11;
const ZIP_METHOD_STORE: u16 = 0;
const ZIP_METHOD_DEFLATE: u16 = 8;

const MAX_BUNDLE_ENTRIES: usize = 512;
const MAX_ENTRY_BYTES: usize = 25 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 150 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    ZipBundle,
    PlainToml,
}

#[derive(Debug, Clone)]
pub struct ExportBundleReport {
    pub path: PathBuf,
    pub bundled_files: usize,
}

#[derive(Debug, Clone)]
pub struct ImportBundleReport {
    pub config: AppConfig,
    pub restored_files: usize,
    pub format: ImportFormat,
}

/// Exports `config` and all referenced custom assets (images & custom audio files) into a portable
/// `.zip` migration archive. Even legacy v1 absolute paths are normalized into `custom/...` entries.
pub fn export_config_bundle(
    config: &AppConfig,
    paths: &AppPaths,
    dest_zip: &Path,
) -> Result<ExportBundleReport, String> {
    let mut cfg = config.clone().normalized();
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut used_names: HashSet<String> = HashSet::new();

    collect_custom_items(
        &mut cfg.custom_pings,
        "pings",
        paths,
        &mut files,
        &mut used_names,
    );
    collect_custom_items(
        &mut cfg.custom_sprays,
        "sprays",
        paths,
        &mut files,
        &mut used_names,
    );
    collect_custom_items(
        &mut cfg.custom_emotes,
        "emotes",
        paths,
        &mut files,
        &mut used_names,
    );

    let toml_text = toml::to_string_pretty(&cfg).map_err(|e| format!("序列化配置失败: {e}"))?;
    let mut entries: Vec<(&str, &[u8], bool)> = Vec::with_capacity(files.len() + 1);
    entries.push(("config.toml", toml_text.as_bytes(), true));
    for (name, data) in &files {
        // Compress non-already-compressed files (e.g. wav/bmp/txt); store png/webp/gif/ogg/mp3 fast.
        let compress = should_deflate(name);
        entries.push((name.as_str(), data.as_slice(), compress));
    }

    let zip_bytes = build_zip(&entries)?;
    if let Some(parent) = dest_zip.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建导出目录失败: {e}"))?;
    }
    let tmp = dest_zip.with_extension("zip.tmp");
    std::fs::write(&tmp, zip_bytes).map_err(|e| format!("写入临时导出包失败: {e}"))?;
    std::fs::rename(&tmp, dest_zip).map_err(|e| format!("保存导出包失败: {e}"))?;

    Ok(ExportBundleReport {
        path: dest_zip.to_path_buf(),
        bundled_files: files.len(),
    })
}

/// Imports either a `.zip` migration bundle (`config.toml` + `custom/...`) or a plain `.toml`
/// configuration file. Validates schema and wheel DAG before touching `paths.custom_dir`.
pub fn import_config_from_file(
    src_path: &Path,
    paths: &AppPaths,
) -> Result<ImportBundleReport, String> {
    let raw = std::fs::read(src_path).map_err(|e| format!("读取导入文件失败: {e}"))?;
    if raw.len() >= 4 && &raw[0..4] == b"PK\x03\x04" {
        import_zip_bytes(&raw, paths)
    } else {
        let text = std::str::from_utf8(&raw)
            .map_err(|_| "导入文件不是有效的 UTF-8 TOML 或 ZIP 迁移包".to_string())?;
        let cfg = AppConfig::parse_strict_toml(text)?;
        Ok(ImportBundleReport {
            config: cfg,
            restored_files: 0,
            format: ImportFormat::PlainToml,
        })
    }
}

fn import_zip_bytes(raw: &[u8], paths: &AppPaths) -> Result<ImportBundleReport, String> {
    let entries = parse_zip(raw)?;
    let mut cfg_bytes: Option<Vec<u8>> = None;
    let mut asset_entries: Vec<(String, Vec<u8>)> = Vec::new();

    for (name, data) in entries {
        let clean = validate_bundle_entry_path(&name)?;
        if clean == "config.toml" {
            cfg_bytes = Some(data);
        } else if clean.starts_with("custom/") {
            asset_entries.push((clean, data));
        }
    }

    let cfg_raw = cfg_bytes.ok_or_else(|| "迁移包中缺少 config.toml".to_string())?;
    let cfg_text =
        std::str::from_utf8(&cfg_raw).map_err(|_| "迁移包中的 config.toml 编码无效".to_string())?;
    let cfg = AppConfig::parse_strict_toml(cfg_text)?;

    // Validation succeeded: now write custom assets into `paths.data_dir`.
    let mut restored = 0usize;
    for (rel, data) in asset_entries {
        let dst = paths.resolve_custom_path(&rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建素材目录失败: {e}"))?;
        }
        std::fs::write(&dst, data).map_err(|e| format!("恢复素材 {} 失败: {e}", rel))?;
        restored += 1;
    }

    Ok(ImportBundleReport {
        config: cfg,
        restored_files: restored,
        format: ImportFormat::ZipBundle,
    })
}

fn collect_custom_items(
    items: &mut [CustomSprayItem],
    category: &str,
    paths: &AppPaths,
    files: &mut BTreeMap<String, Vec<u8>>,
    used_names: &mut HashSet<String>,
) {
    for item in items {
        let img_path = paths.resolve_custom_path(&item.file_path);
        if let Ok(bytes) = std::fs::read(&img_path) {
            let rel = unique_bundle_rel(category, &item.id, &img_path, used_names);
            files.insert(rel.clone(), bytes);
            item.file_path = rel;
        }
        if let Some(snd) = item.sound.clone()
            && let Some(snd_path) = paths.resolve_custom_sound_path(&snd)
            && let Ok(bytes) = std::fs::read(&snd_path)
        {
            let stem = snd_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&item.id);
            let rel = unique_bundle_rel("sounds", stem, &snd_path, used_names);
            files.insert(rel.clone(), bytes);
            item.sound = Some(format!("file:{rel}"));
        }
    }
}

fn unique_bundle_rel(
    category: &str,
    id: &str,
    src_path: &Path,
    used_names: &mut HashSet<String>,
) -> String {
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or_else(|| "bin".into());
    let base = sanitize_stem(id);
    let mut candidate = format!("custom/{category}/{base}.{ext}");
    let mut suffix = 2usize;
    while !used_names.insert(candidate.clone()) {
        candidate = format!("custom/{category}/{base}_{suffix}.{ext}");
        suffix += 1;
    }
    candidate
}

fn should_deflate(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !(lower.ends_with(".png")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".ogg")
        || lower.ends_with(".mp3"))
}

fn validate_bundle_entry_path(raw: &str) -> Result<String, String> {
    if raw.is_empty() || raw.contains('\0') || raw.contains('\\') || raw.contains(':') {
        return Err(format!("迁移包包含非法路径: {raw}"));
    }
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("迁移包包含空路径".into());
    }
    let mut parts: Vec<&str> = Vec::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(s) => {
                let st = s.to_str().ok_or_else(|| format!("路径编码无效: {raw}"))?;
                parts.push(st);
            }
            _ => return Err(format!("迁移包拒绝越界路径: {raw}")),
        }
    }
    let clean = parts.join("/");
    if clean == "config.toml" {
        return Ok(clean);
    }
    if parts.len() >= 2 && parts[0] == "custom" {
        return Ok(clean);
    }
    Err(format!("迁移包包含未授权路径: {raw}"))
}

fn build_zip(entries: &[(&str, &[u8], bool)]) -> Result<Vec<u8>, String> {
    struct CdEntry {
        name: Vec<u8>,
        method: u16,
        crc: u32,
        comp_len: u32,
        uncomp_len: u32,
        local_offset: u32,
    }

    let mut out = Vec::new();
    let mut cd = Vec::with_capacity(entries.len());

    for &(name, data, use_deflate) in entries {
        let name_bytes = name.as_bytes();
        let name_len =
            u16::try_from(name_bytes.len()).map_err(|_| format!("文件名过长: {name}"))?;
        let uncomp_len =
            u32::try_from(data.len()).map_err(|_| format!("文件超过 ZIP 大小限制: {name}"))?;
        let crc = crc32fast::hash(data);
        let (method, payload): (u16, Vec<u8>) = if use_deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(data)
                .map_err(|e| format!("压缩 {name} 失败: {e}"))?;
            let compressed = enc
                .finish()
                .map_err(|e| format!("完成压缩 {name} 失败: {e}"))?;
            if compressed.len() < data.len() {
                (ZIP_METHOD_DEFLATE, compressed)
            } else {
                (ZIP_METHOD_STORE, data.to_vec())
            }
        } else {
            (ZIP_METHOD_STORE, data.to_vec())
        };
        let comp_len =
            u32::try_from(payload.len()).map_err(|_| format!("压缩数据超限: {name}"))?;
        let local_offset =
            u32::try_from(out.len()).map_err(|_| "ZIP 归档大小超限".to_string())?;

        // Local file header
        out.extend_from_slice(&ZIP_LOCAL_HEADER_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
        out.extend_from_slice(&ZIP_FLAG_UTF8.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_len.to_le_bytes());
        out.extend_from_slice(&uncomp_len.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&payload);

        cd.push(CdEntry {
            name: name_bytes.to_vec(),
            method,
            crc,
            comp_len,
            uncomp_len,
            local_offset,
        });
    }

    let cd_offset = u32::try_from(out.len()).map_err(|_| "ZIP 偏移超限".to_string())?;
    for entry in &cd {
        let name_len = entry.name.len() as u16;
        out.extend_from_slice(&ZIP_CENTRAL_HEADER_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version made by
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&ZIP_FLAG_UTF8.to_le_bytes());
        out.extend_from_slice(&entry.method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&entry.crc.to_le_bytes());
        out.extend_from_slice(&entry.comp_len.to_le_bytes());
        out.extend_from_slice(&entry.uncomp_len.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra
        out.extend_from_slice(&0u16.to_le_bytes()); // comment
        out.extend_from_slice(&0u16.to_le_bytes()); // disk
        out.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        out.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        out.extend_from_slice(&entry.local_offset.to_le_bytes());
        out.extend_from_slice(&entry.name);
    }
    let cd_size = (out.len() as u32).saturating_sub(cd_offset);
    let count = u16::try_from(cd.len()).map_err(|_| "ZIP 条目过多".to_string())?;

    // End of central directory record
    out.extend_from_slice(&ZIP_EOCD_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    Ok(out)
}

fn read_u16_le(buf: &[u8], off: usize) -> Result<u16, String> {
    let slice = buf
        .get(off..off + 2)
        .ok_or_else(|| "ZIP 文件截断".to_string())?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Result<u32, String> {
    let slice = buf
        .get(off..off + 4)
        .ok_or_else(|| "ZIP 文件截断".to_string())?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn parse_zip(buf: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if buf.len() < 22 {
        return Err("ZIP 文件不完整".into());
    }
    // Locate EOCD scanning backwards (max comment 65535 bytes)
    let min_pos = buf.len().saturating_sub(22 + 65535);
    let mut eocd_pos = None;
    for pos in (min_pos..=buf.len() - 22).rev() {
        if read_u32_le(buf, pos)? == ZIP_EOCD_SIG {
            eocd_pos = Some(pos);
            break;
        }
    }
    let eocd = eocd_pos.ok_or_else(|| "未找到 ZIP 目录尾记录".to_string())?;
    let total_entries = read_u16_le(buf, eocd + 10)? as usize;
    if total_entries > MAX_BUNDLE_ENTRIES {
        return Err(format!("ZIP 条目过多（超过 {MAX_BUNDLE_ENTRIES}）"));
    }
    let cd_size = read_u32_le(buf, eocd + 12)? as usize;
    let cd_offset = read_u32_le(buf, eocd + 16)? as usize;
    if cd_offset.saturating_add(cd_size) > buf.len() {
        return Err("ZIP 中央目录越界".into());
    }

    let mut out = Vec::with_capacity(total_entries);
    let mut total_uncompressed = 0usize;
    let mut pos = cd_offset;

    for _ in 0..total_entries {
        if read_u32_le(buf, pos)? != ZIP_CENTRAL_HEADER_SIG {
            return Err("ZIP 中央目录签名无效".into());
        }
        let method = read_u16_le(buf, pos + 10)?;
        let expected_crc = read_u32_le(buf, pos + 16)?;
        let comp_len = read_u32_le(buf, pos + 20)? as usize;
        let uncomp_len = read_u32_le(buf, pos + 24)? as usize;
        let name_len = read_u16_le(buf, pos + 28)? as usize;
        let extra_len = read_u16_le(buf, pos + 30)? as usize;
        let comment_len = read_u16_le(buf, pos + 32)? as usize;
        let local_offset = read_u32_le(buf, pos + 42)? as usize;

        if uncomp_len > MAX_ENTRY_BYTES {
            return Err("ZIP 单文件超出安全大小限制".into());
        }
        total_uncompressed = total_uncompressed.saturating_add(uncomp_len);
        if total_uncompressed > MAX_TOTAL_BYTES {
            return Err("ZIP 解压总大小超出安全限制".into());
        }

        let name_start = pos + 46;
        let name_end = name_start + name_len;
        let name_slice = buf
            .get(name_start..name_end)
            .ok_or_else(|| "ZIP 文件名越界".to_string())?;
        let name = std::str::from_utf8(name_slice)
            .map_err(|_| "ZIP 文件名编码无效".to_string())?
            .to_string();
        pos = name_end + extra_len + comment_len;

        // Skip directory entries
        if name.ends_with('/') {
            continue;
        }

        if read_u32_le(buf, local_offset)? != ZIP_LOCAL_HEADER_SIG {
            return Err(format!("ZIP 条目本地头无效: {name}"));
        }
        let l_name_len = read_u16_le(buf, local_offset + 26)? as usize;
        let l_extra_len = read_u16_le(buf, local_offset + 28)? as usize;
        let data_start = local_offset + 30 + l_name_len + l_extra_len;
        let data_end = data_start
            .checked_add(comp_len)
            .ok_or_else(|| "ZIP 数据偏移溢出".to_string())?;
        let comp_slice = buf
            .get(data_start..data_end)
            .ok_or_else(|| format!("ZIP 数据越界: {name}"))?;

        let data = match method {
            ZIP_METHOD_STORE => comp_slice.to_vec(),
            ZIP_METHOD_DEFLATE => {
                let dec = DeflateDecoder::new(comp_slice);
                let mut decoded = Vec::with_capacity(uncomp_len.min(1024 * 1024));
                dec.take((MAX_ENTRY_BYTES + 1) as u64)
                    .read_to_end(&mut decoded)
                    .map_err(|e| format!("解压 {name} 失败: {e}"))?;
                if decoded.len() > MAX_ENTRY_BYTES {
                    return Err("ZIP 解压数据超出安全限制".into());
                }
                decoded
            }
            other => return Err(format!("不支持的 ZIP 压缩算法 ({other}): {name}")),
        };

        if data.len() != uncomp_len || crc32fast::hash(&data) != expected_crc {
            return Err(format!("ZIP 校验失败（文件损坏）: {name}"));
        }
        out.push((name, data));
    }

    Ok(out)
}
