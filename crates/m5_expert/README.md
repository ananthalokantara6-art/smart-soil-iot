# m5_expert

**M5 - Sistem pakar khusus tanaman**. Milik kelompok 5.

Trait yang diimplementasikan: `RuleEvaluator` (sebagai `Plugin`), `PlantCatalog`, `RuleRepository`.

Rencana lengkap: [`docs/modules/m5-expert.md`](../../docs/modules/m5-expert.md).

## Struktur

- `src/lib.rs` — `BasicRuleEvaluator`: aturan tetap generik (waterlogging/kekeringan), dipakai
  sebagai fallback.
- `src/catalog.rs` — `InMemoryPlantCatalog`: katalog tanaman untuk dashboard pakar (tambah
  tanaman, filter petak berdasarkan tanaman yang ditanam lewat `assign_plot`/`plots_by_plant`).
- `src/knowledge_base.rs` — `InMemoryRuleRepository` (aturan perlakuan per tanaman yang bisa
  ditulis pakar, versi otomatis `v1`/`v2`/... dengan riwayat) dan `KnowledgeBaseRuleEvaluator`
  (`RuleEvaluator` yang memakai aturan tersebut, jatuh ke `BasicRuleEvaluator` bila tak ada yang
  cocok).
- `src/api.rs` + `web/` — dashboard pakar lewat HTTP (axum): tambah tanaman, tambah/ubah aturan
  perlakuan, filter petak berdasarkan tanaman yang ditanam. Dashboard ini milik M5 sendiri
  (data/domain tanaman), terpisah dari dashboard time-series M3.

## Menjalankan dashboard pakar

```bash
cargo run -p m5_expert --example expert_dashboard
```

Buka `http://127.0.0.1:3001` (sudah terisi data contoh: tanaman "nanas"/"padi-gambut" dan satu
aturan perlakuan). Endpoint API: `GET/POST /api/v1/plants`, `GET/POST /api/v1/plots`,
`GET/POST /api/v1/rules`.

## Status

Mesin aturan dasar, basis pengetahuan pakar (katalog tanaman + aturan perlakuan bervesi), dan
dashboard HTTP-nya sudah berjalan dengan penyimpanan in-memory. Belum ada: penyimpanan tahan
restart (database) dan penyambungan ke `apps/soil_server`/dashboard M3 (saat ini dashboard M5
berdiri sendiri di port terpisah). Baca TODO di kepala `src/lib.rs`, lalu ganti/kembangkan tanpa
mengubah tanda tangan trait di `soil_contracts`.

## Aturan

- Hanya bergantung pada `soil_contracts` (jangan import crate modul lain).
- Tiap fitur harus punya tes dan dicatat di `docs/verification-matrix.md`.
- Perubahan kontrak: ajukan PR ke `crates/soil_contracts`, review oleh lead.
- Rencana modul: `docs/modules/`.

## Menjalankan tes

```bash
cargo test -p m5_expert
```
