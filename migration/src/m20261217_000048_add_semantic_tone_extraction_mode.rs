//! `media_analysis_semantic_tone.extraction_mode` and `.vocab_version`: which feature extraction
//! made a row (`full_285d`, `fallback_61d`, `custom_187d`) and which vocabulary named its tags.
//! A row written before this migration has neither recorded, and is `unknown`: its extraction is
//! never guessed from its tempo (a 5 s full 285-D clip also has a tempo of 0).

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if !manager
            .has_column("media_analysis_semantic_tone", "extraction_mode")
            .await?
        {
            manager
                .alter_table(
                    Table::alter()
                        .table(MediaAnalysisSemanticTone::Table)
                        .add_column(
                            ColumnDef::new(MediaAnalysisSemanticTone::ExtractionMode)
                                .text()
                                .not_null()
                                .default("unknown"),
                        )
                        .to_owned(),
                )
                .await?;
        }
        if !manager
            .has_column("media_analysis_semantic_tone", "vocab_version")
            .await?
        {
            manager
                .alter_table(
                    Table::alter()
                        .table(MediaAnalysisSemanticTone::Table)
                        .add_column(
                            ColumnDef::new(MediaAnalysisSemanticTone::VocabVersion)
                                .text()
                                .not_null()
                                .default(""),
                        )
                        .to_owned(),
                )
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for (name, column) in [
            ("vocab_version", MediaAnalysisSemanticTone::VocabVersion),
            ("extraction_mode", MediaAnalysisSemanticTone::ExtractionMode),
        ] {
            if manager
                .has_column("media_analysis_semantic_tone", name)
                .await?
            {
                manager
                    .alter_table(
                        Table::alter()
                            .table(MediaAnalysisSemanticTone::Table)
                            .drop_column(column)
                            .to_owned(),
                    )
                    .await?;
            }
        }
        Ok(())
    }
}

#[derive(DeriveIden)]
enum MediaAnalysisSemanticTone {
    Table,
    ExtractionMode,
    VocabVersion,
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm_migration::MigratorTrait;
    use sea_orm_migration::sea_orm::Database;

    #[tokio::test]
    async fn the_columns_are_added_once_and_dropped_cleanly() {
        let _ = crate::initialize_node_id("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_owned());
        let db = Database::connect("sqlite::memory:").await.unwrap();
        crate::Migrator::up(&db, None).await.unwrap();
        let manager = SchemaManager::new(&db);
        Migration.up(&manager).await.unwrap();
        assert!(
            manager
                .has_column("media_analysis_semantic_tone", "extraction_mode")
                .await
                .unwrap()
        );
        assert!(
            manager
                .has_column("media_analysis_semantic_tone", "vocab_version")
                .await
                .unwrap()
        );
        Migration.down(&manager).await.unwrap();
        assert!(
            !manager
                .has_column("media_analysis_semantic_tone", "extraction_mode")
                .await
                .unwrap()
        );
        Migration.up(&manager).await.unwrap();
    }

    /// The three ways a database gets here: a new one (the whole migrator), an upstream one (up to
    /// `000047`, no columns) and a fork one (the columns and the old name recorded). Running the
    /// migration again changes nothing in any of them.
    #[tokio::test]
    async fn it_is_idempotent_on_every_upgrade_path() {
        let _ = crate::initialize_node_id("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_owned());
        let db = Database::connect("sqlite::memory:").await.unwrap();
        crate::Migrator::up(&db, None).await.unwrap();
        let manager = SchemaManager::new(&db);
        // The columns are there once the migrator is done; two more runs add none.
        Migration.up(&manager).await.unwrap();
        Migration.up(&manager).await.unwrap();
        let count = |column: &'static str| {
            let manager = &manager;
            async move {
                manager
                    .has_column("media_analysis_semantic_tone", column)
                    .await
                    .unwrap()
            }
        };
        assert!(count("extraction_mode").await);
        assert!(count("vocab_version").await);
        // An upstream database has neither column: the migration adds them.
        Migration.down(&manager).await.unwrap();
        assert!(!count("extraction_mode").await);
        Migration.up(&manager).await.unwrap();
        assert!(count("extraction_mode").await);
        // A fork database has the columns and the old name recorded: the old name is a no-op that
        // sea-orm accepts, and the migration finds the columns there.
        let applied = crate::Migrator::get_applied_migrations(&db).await.unwrap();
        assert!(
            applied
                .iter()
                .any(|m| m.name() == "m20261213_000045_add_semantic_tone_extraction_mode")
        );
        crate::Migrator::up(&db, None).await.unwrap();
        assert!(count("vocab_version").await);
    }
}
