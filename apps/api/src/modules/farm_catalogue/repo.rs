//! farm_equipment_categories and farm_equipment SQL. Every statement filters `workspace_id`.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::PgExecutor;
use uuid::Uuid;

/// A stored category.
pub struct CategoryRow {
    pub id: Uuid,
    pub code: String,
    pub name_en: String,
    pub name_sw: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A new category; `id` None = server picks.
pub struct NewCategory {
    pub id: Option<Uuid>,
    pub code: String,
    pub name_en: String,
    pub name_sw: String,
}

/// A stored machine with its category and currency.
pub struct EquipmentRow {
    pub id: Uuid,
    pub category_id: Uuid,
    pub category_code: String,
    pub category_name_en: String,
    pub category_name_sw: String,
    pub code: String,
    pub name_en: String,
    pub name_sw: String,
    pub rated_power_kw: Option<Decimal>,
    pub typical_hours_per_day: Option<Decimal>,
    pub typical_days_per_week: Option<Decimal>,
    pub can_rent: bool,
    pub can_buy: bool,
    pub indicative_price_minor: Option<i64>,
    pub indicative_rent_per_day_minor: Option<i64>,
    pub currency_id: Uuid,
    pub currency: String,
    pub decimals: i16,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A new machine; `id` None = server picks.
pub struct NewEquipment {
    pub id: Option<Uuid>,
    pub category_id: Uuid,
    pub code: String,
    pub name_en: String,
    pub name_sw: String,
    pub rated_power_kw: Option<Decimal>,
    pub typical_hours_per_day: Option<Decimal>,
    pub typical_days_per_week: Option<Decimal>,
    pub can_rent: bool,
    pub can_buy: bool,
    pub indicative_price_minor: Option<i64>,
    pub indicative_rent_per_day_minor: Option<i64>,
    pub currency_id: Uuid,
}

/// One page of categories by English name (`active` None = all), and the count.
pub async fn list_categories(
    db: &sqlx::PgPool,
    workspace_id: Uuid,
    active: Option<bool>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<CategoryRow>, i64), sqlx::Error> {
    let rows = sqlx::query_as!(
        CategoryRow,
        "SELECT id, code, name_en, name_sw, is_active, created_at, updated_at
         FROM farm_equipment_categories
         WHERE workspace_id = $1 AND ($2::bool IS NULL OR is_active = $2)
         ORDER BY name_en, id LIMIT $3 OFFSET $4",
        workspace_id,
        active,
        limit,
        offset,
    )
    .fetch_all(db)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM farm_equipment_categories
           WHERE workspace_id = $1 AND ($2::bool IS NULL OR is_active = $2)"#,
        workspace_id,
        active,
    )
    .fetch_one(db)
    .await?;
    Ok((rows, total))
}

/// One category of this workspace.
pub async fn find_category(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<CategoryRow>, sqlx::Error> {
    sqlx::query_as!(
        CategoryRow,
        "SELECT id, code, name_en, name_sw, is_active, created_at, updated_at
         FROM farm_equipment_categories WHERE workspace_id = $1 AND id = $2",
        workspace_id,
        id,
    )
    .fetch_optional(db)
    .await
}

/// Insert a category.
pub async fn insert_category(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    c: &NewCategory,
) -> Result<CategoryRow, sqlx::Error> {
    sqlx::query_as!(
        CategoryRow,
        "INSERT INTO farm_equipment_categories (id, workspace_id, code, name_en, name_sw)
         VALUES (coalesce($1, uuidv7()), $2, $3, $4, $5)
         RETURNING id, code, name_en, name_sw, is_active, created_at, updated_at",
        c.id,
        workspace_id,
        c.code,
        c.name_en,
        c.name_sw,
    )
    .fetch_one(db)
    .await
}

/// One page of machines by English name (`active` None = all), and the count.
pub async fn list_equipment(
    db: &sqlx::PgPool,
    workspace_id: Uuid,
    active: Option<bool>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<EquipmentRow>, i64), sqlx::Error> {
    let rows = sqlx::query_as!(
        EquipmentRow,
        "SELECT e.id, e.category_id, k.code AS category_code, k.name_en AS category_name_en,
                k.name_sw AS category_name_sw, e.code, e.name_en, e.name_sw, e.rated_power_kw,
                e.typical_hours_per_day, e.typical_days_per_week, e.can_rent, e.can_buy,
                e.indicative_price_minor, e.indicative_rent_per_day_minor, e.currency_id,
                c.asset_type AS currency, c.decimals, e.is_active, e.created_at, e.updated_at
         FROM farm_equipment e
         JOIN farm_equipment_categories k ON k.id = e.category_id
         JOIN currencies c ON c.id = e.currency_id
         WHERE e.workspace_id = $1 AND ($2::bool IS NULL OR e.is_active = $2)
         ORDER BY e.name_en, e.id LIMIT $3 OFFSET $4",
        workspace_id,
        active,
        limit,
        offset,
    )
    .fetch_all(db)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM farm_equipment
           WHERE workspace_id = $1 AND ($2::bool IS NULL OR is_active = $2)"#,
        workspace_id,
        active,
    )
    .fetch_one(db)
    .await?;
    Ok((rows, total))
}

/// One machine of this workspace.
pub async fn find_equipment(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<Option<EquipmentRow>, sqlx::Error> {
    sqlx::query_as!(
        EquipmentRow,
        "SELECT e.id, e.category_id, k.code AS category_code, k.name_en AS category_name_en,
                k.name_sw AS category_name_sw, e.code, e.name_en, e.name_sw, e.rated_power_kw,
                e.typical_hours_per_day, e.typical_days_per_week, e.can_rent, e.can_buy,
                e.indicative_price_minor, e.indicative_rent_per_day_minor, e.currency_id,
                c.asset_type AS currency, c.decimals, e.is_active, e.created_at, e.updated_at
         FROM farm_equipment e
         JOIN farm_equipment_categories k ON k.id = e.category_id
         JOIN currencies c ON c.id = e.currency_id
         WHERE e.workspace_id = $1 AND e.id = $2",
        workspace_id,
        id,
    )
    .fetch_optional(db)
    .await
}

/// Insert a machine; its id.
pub async fn insert_equipment(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    e: &NewEquipment,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO farm_equipment (id, workspace_id, category_id, code, name_en, name_sw,
             rated_power_kw, typical_hours_per_day, typical_days_per_week, can_rent, can_buy,
             indicative_price_minor, indicative_rent_per_day_minor, currency_id)
         VALUES (coalesce($1, uuidv7()), $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
         RETURNING id",
        e.id,
        workspace_id,
        e.category_id,
        e.code,
        e.name_en,
        e.name_sw,
        e.rated_power_kw,
        e.typical_hours_per_day,
        e.typical_days_per_week,
        e.can_rent,
        e.can_buy,
        e.indicative_price_minor,
        e.indicative_rent_per_day_minor,
        e.currency_id,
    )
    .fetch_one(db)
    .await
}

/// A loan LISTING: indicative range only, no finance terms.
#[derive(sqlx::FromRow)]
pub struct LoanRow {
    pub id: Uuid,
    pub code: String,
    pub name_en: String,
    pub name_sw: String,
    pub description_en: Option<String>,
    pub description_sw: Option<String>,
    pub indicative_min_minor: i64,
    pub indicative_max_minor: i64,
    pub currency_id: Uuid,
    pub currency: String,
    pub decimals: i16,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewLoan {
    pub id: Option<Uuid>,
    pub code: String,
    pub name_en: String,
    pub name_sw: String,
    pub description_en: Option<String>,
    pub description_sw: Option<String>,
    pub indicative_min_minor: i64,
    pub indicative_max_minor: i64,
    pub currency_id: Uuid,
}

/// Loan listings by English name; `id` picks one.
pub async fn loans(
    db: &sqlx::PgPool,
    workspace_id: Uuid,
    id: Option<Uuid>,
    active: Option<bool>,
    limit: i64,
    offset: i64,
) -> Result<(Vec<LoanRow>, i64), sqlx::Error> {
    let rows = sqlx::query_as!(
        LoanRow,
        r#"SELECT l.id, l.code, l.name_en, l.name_sw, l.description_en, l.description_sw,
                  l.indicative_min_minor, l.indicative_max_minor, l.currency_id,
                  c.asset_type AS currency, c.decimals, l.is_active, l.created_at, l.updated_at
           FROM farm_loan_products l JOIN currencies c ON c.id = l.currency_id
           WHERE l.workspace_id = $1 AND ($2::uuid IS NULL OR l.id = $2)
             AND ($3::bool IS NULL OR l.is_active = $3)
           ORDER BY l.name_en, l.id LIMIT $4 OFFSET $5"#,
        workspace_id,
        id,
        active,
        limit,
        offset,
    )
    .fetch_all(db)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM farm_loan_products
           WHERE workspace_id = $1 AND ($2::uuid IS NULL OR id = $2)
             AND ($3::bool IS NULL OR is_active = $3)"#,
        workspace_id,
        id,
        active,
    )
    .fetch_one(db)
    .await?;
    Ok((rows, total))
}

pub async fn insert_loan(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    l: &NewLoan,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO farm_loan_products (id, workspace_id, code, name_en, name_sw, description_en,
             description_sw, indicative_min_minor, indicative_max_minor, currency_id)
         VALUES (coalesce($1, uuidv7()), $2, $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING id",
        l.id,
        workspace_id,
        l.code,
        l.name_en,
        l.name_sw,
        l.description_en,
        l.description_sw,
        l.indicative_min_minor,
        l.indicative_max_minor,
        l.currency_id,
    )
    .fetch_one(db)
    .await
}

/// Only these two tables may be managed through the catalogue.
#[derive(Clone, Copy)]
pub enum Listing {
    Equipment,
    Loan,
}

impl Listing {
    fn table(self) -> &'static str {
        match self {
            Self::Equipment => "farm_equipment",
            Self::Loan => "farm_loan_products",
        }
    }
}

pub async fn lock_listing(
    conn: &mut sqlx::PgConnection,
    ws: Uuid,
    listing: Listing,
    id: Uuid,
) -> Result<Option<(DateTime<Utc>, Uuid)>, sqlx::Error> {
    let sql = match listing {
        Listing::Equipment => {
            "SELECT updated_at, currency_id FROM farm_equipment WHERE workspace_id=$1 AND id=$2 FOR UPDATE"
        }
        Listing::Loan => {
            "SELECT updated_at, currency_id FROM farm_loan_products WHERE workspace_id=$1 AND id=$2 FOR UPDATE"
        }
    };
    sqlx::query_as(sql)
        .bind(ws)
        .bind(id)
        .fetch_optional(conn)
        .await
}

pub async fn set_active(
    conn: &mut sqlx::PgConnection,
    ws: Uuid,
    listing: Listing,
    id: Uuid,
    active: bool,
) -> Result<(), sqlx::Error> {
    let sql = match listing {
        Listing::Equipment => {
            "UPDATE farm_equipment SET is_active=$3, updated_at=clock_timestamp() WHERE workspace_id=$1 AND id=$2 AND is_active <> $3"
        }
        Listing::Loan => {
            "UPDATE farm_loan_products SET is_active=$3, updated_at=clock_timestamp() WHERE workspace_id=$1 AND id=$2 AND is_active <> $3"
        }
    };
    sqlx::query(sql)
        .bind(ws)
        .bind(id)
        .bind(active)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn update_equipment(
    conn: &mut sqlx::PgConnection,
    ws: Uuid,
    id: Uuid,
    e: &NewEquipment,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE farm_equipment SET category_id=$3, code=$4, name_en=$5, name_sw=$6,
             rated_power_kw=$7, typical_hours_per_day=$8, typical_days_per_week=$9, can_rent=$10,
             can_buy=$11, indicative_price_minor=$12, indicative_rent_per_day_minor=$13,
             updated_at=clock_timestamp() WHERE workspace_id=$1 AND id=$2",
    )
    .bind(ws)
    .bind(id)
    .bind(e.category_id)
    .bind(&e.code)
    .bind(&e.name_en)
    .bind(&e.name_sw)
    .bind(e.rated_power_kw)
    .bind(e.typical_hours_per_day)
    .bind(e.typical_days_per_week)
    .bind(e.can_rent)
    .bind(e.can_buy)
    .bind(e.indicative_price_minor)
    .bind(e.indicative_rent_per_day_minor)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn update_loan(
    conn: &mut sqlx::PgConnection,
    ws: Uuid,
    id: Uuid,
    l: &NewLoan,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE farm_loan_products SET code=$3, name_en=$4, name_sw=$5, description_en=$6,
             description_sw=$7, indicative_min_minor=$8, indicative_max_minor=$9,
             updated_at=clock_timestamp() WHERE workspace_id=$1 AND id=$2",
    )
    .bind(ws)
    .bind(id)
    .bind(&l.code)
    .bind(&l.name_en)
    .bind(&l.name_sw)
    .bind(&l.description_en)
    .bind(&l.description_sw)
    .bind(l.indicative_min_minor)
    .bind(l.indicative_max_minor)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn history(
    db: &sqlx::PgPool,
    ws: Uuid,
    listing: Listing,
    id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<(Vec<super::dto::CatalogueHistoryEntry>, i64), sqlx::Error> {
    let total = sqlx::query_scalar(
        "SELECT count(*) FROM farm_audit_log WHERE workspace_id=$1 AND table_name=$2 AND record_id=$3")
        .bind(ws).bind(listing.table()).bind(id).fetch_one(db).await?;
    let rows = sqlx::query_as(
        "SELECT a.id::text AS id, a.occurred_at, nullif(trim(concat_ws(' ', u.first_name, u.last_name)), '') AS actor_name,
           CASE WHEN a.action='insert' THEN 'created'
             WHEN a.before->'is_active' IS DISTINCT FROM a.after->'is_active'
             THEN CASE WHEN (a.after->>'is_active')::bool THEN 'restored' ELSE 'retired' END
             ELSE 'edited' END AS action,
           ARRAY(SELECT k FROM jsonb_object_keys(a.after) k
             WHERE a.action='update' AND a.before->k IS DISTINCT FROM a.after->k AND k IN
             ('code','category_id','name_en','name_sw','description_en','description_sw','can_rent','can_buy',
              'rated_power_kw','typical_hours_per_day','typical_days_per_week','indicative_price_minor',
              'indicative_rent_per_day_minor','indicative_min_minor','indicative_max_minor') ORDER BY k) AS changed_fields
         FROM farm_audit_log a LEFT JOIN users u ON u.id=a.actor_id
         WHERE a.workspace_id=$1 AND a.table_name=$2 AND a.record_id=$3
         ORDER BY a.occurred_at DESC, a.id DESC LIMIT $4 OFFSET $5")
        .bind(ws).bind(listing.table()).bind(id).bind(limit).bind(offset).fetch_all(db).await?;
    Ok((rows, total))
}

pub async fn find_loan(
    db: impl PgExecutor<'_>,
    ws: Uuid,
    id: Uuid,
) -> Result<Option<LoanRow>, sqlx::Error> {
    sqlx::query_as::<_, LoanRow>(
        "SELECT l.id, l.code, l.name_en, l.name_sw, l.description_en, l.description_sw,
          l.indicative_min_minor, l.indicative_max_minor, l.currency_id,
          c.asset_type AS currency, c.decimals, l.is_active, l.created_at, l.updated_at
         FROM farm_loan_products l JOIN currencies c ON c.id=l.currency_id
         WHERE l.workspace_id=$1 AND l.id=$2",
    )
    .bind(ws)
    .bind(id)
    .fetch_optional(db)
    .await
}
