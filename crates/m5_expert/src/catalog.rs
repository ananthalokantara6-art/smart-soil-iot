//! Katalog tanaman untuk dashboard pakar: "tambah tanaman" dan
//! "filter nama tanaman yang ditanam".
//!
//! Ini implementasi `PlantCatalog` di memori, dipakai untuk tes dan demo. Server utama
//! (`soil_server`) memakai `OrmPlatform` M3 yang menyimpan katalog di database Supabase,
//! lewat trait `PlantCatalog` yang sama.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::sync::RwLock;

use async_trait::async_trait;
use soil_contracts::{ContractError, PlantCatalog, PlantId, PlantProfile, PlotId, Result};

fn plants_lock_error<E>(_: E) -> ContractError {
    ContractError::Storage("lock katalog tanaman rusak".into())
}

fn plots_lock_error<E>(_: E) -> ContractError {
    ContractError::Storage("lock pemetaan petak rusak".into())
}

/// Implementasi `PlantCatalog` di memori. Menyimpan daftar tanaman yang didaftarkan
/// pakar beserta pemetaan petak -> tanaman yang sedang ditanam di petak itu.
///
/// Tanaman disimpan di `BTreeMap` berkunci id, sehingga `list_plants` otomatis terurut
/// tanpa perlu mengurutkan (dan memutasi) hasilnya.
#[derive(Default)]
pub struct InMemoryPlantCatalog {
    plants: RwLock<BTreeMap<String, PlantProfile>>,
    plot_assignments: RwLock<HashMap<PlotId, PlantId>>,
}

impl InMemoryPlantCatalog {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl PlantCatalog for InMemoryPlantCatalog {
    async fn list_plants(&self) -> Result<Vec<PlantProfile>> {
        Ok(self
            .plants
            .read()
            .map_err(plants_lock_error)?
            .values()
            .cloned()
            .collect())
    }

    async fn add_plant(&self, profile: PlantProfile) -> Result<()> {
        match self
            .plants
            .write()
            .map_err(plants_lock_error)?
            .entry(profile.plant_id.0.clone())
        {
            Entry::Occupied(_) => Err(ContractError::Validation(format!(
                "tanaman '{}' sudah terdaftar",
                profile.plant_id
            ))),
            Entry::Vacant(slot) => {
                slot.insert(profile);
                Ok(())
            }
        }
    }

    async fn assign_plot(&self, plot_id: PlotId, plant_id: PlantId) -> Result<()> {
        let known = self
            .plants
            .read()
            .map_err(plants_lock_error)?
            .contains_key(&plant_id.0);
        if !known {
            return Err(ContractError::NotFound(format!(
                "tanaman '{plant_id}' belum terdaftar di katalog"
            )));
        }

        self.plot_assignments
            .write()
            .map_err(plots_lock_error)?
            .insert(plot_id, plant_id);
        Ok(())
    }

    async fn plots_by_plant(&self, plant_id: &PlantId) -> Result<Vec<PlotId>> {
        Ok(self
            .plot_assignments
            .read()
            .map_err(plots_lock_error)?
            .iter()
            .filter(|(_, p)| *p == plant_id)
            .map(|(plot, _)| *plot)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str) -> PlantProfile {
        PlantProfile {
            plant_id: PlantId::new(id),
            display_name: id.to_string(),
            applicable_stages: vec![],
            notes: None,
        }
    }

    #[tokio::test]
    async fn add_plant_then_list_returns_it() {
        let catalog = InMemoryPlantCatalog::new();
        catalog.add_plant(profile("nanas")).await.unwrap();

        let plants = catalog.list_plants().await.unwrap();
        assert_eq!(plants.len(), 1);
        assert_eq!(plants[0].plant_id, PlantId::new("nanas"));
    }

    #[tokio::test]
    async fn list_plants_is_sorted_by_id() {
        let catalog = InMemoryPlantCatalog::new();
        catalog.add_plant(profile("padi-gambut")).await.unwrap();
        catalog.add_plant(profile("jagung")).await.unwrap();
        catalog.add_plant(profile("nanas")).await.unwrap();

        let ids: Vec<String> = catalog
            .list_plants()
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.plant_id.0)
            .collect();
        assert_eq!(ids, ["jagung", "nanas", "padi-gambut"]);
    }

    #[tokio::test]
    async fn add_plant_rejects_duplicate_id() {
        let catalog = InMemoryPlantCatalog::new();
        catalog.add_plant(profile("nanas")).await.unwrap();

        let err = catalog.add_plant(profile("nanas")).await.unwrap_err();
        assert!(matches!(err, ContractError::Validation(_)));
    }

    #[tokio::test]
    async fn assign_plot_requires_known_plant() {
        let catalog = InMemoryPlantCatalog::new();
        let err = catalog
            .assign_plot(PlotId::new(), PlantId::new("nanas"))
            .await
            .unwrap_err();
        assert!(matches!(err, ContractError::NotFound(_)));
    }

    #[tokio::test]
    async fn plots_by_plant_filters_by_assignment() {
        let catalog = InMemoryPlantCatalog::new();
        catalog.add_plant(profile("nanas")).await.unwrap();
        catalog.add_plant(profile("padi-gambut")).await.unwrap();

        let (plot_nanas, plot_padi) = (PlotId::new(), PlotId::new());
        catalog
            .assign_plot(plot_nanas, PlantId::new("nanas"))
            .await
            .unwrap();
        catalog
            .assign_plot(plot_padi, PlantId::new("padi-gambut"))
            .await
            .unwrap();

        let nanas_plots = catalog
            .plots_by_plant(&PlantId::new("nanas"))
            .await
            .unwrap();
        assert_eq!(nanas_plots, vec![plot_nanas]);

        let unknown_plots = catalog
            .plots_by_plant(&PlantId::new("jagung"))
            .await
            .unwrap();
        assert!(unknown_plots.is_empty());
    }
}
