use axum::{
    Router,
    extract::{Query, State},
    response::IntoResponse,
    routing::get,
};
use axum_valid::Valid;
use serde::{Deserialize, Serialize};
use sqlx::{
    MySql, QueryBuilder,
    prelude::FromRow,
    types::time::{Date, Time},
};
use tracing::info;
use validator::{Validate, ValidationError};

use crate::{
    models::{ApiResponse, AppError, Metadata},
    state::AppState,
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(get_all))
}

#[derive(Debug, Serialize, FromRow)]
struct InpatientList {
    no_rawat: String,
    no_rawat_encoded: String,
    no_rkm_medis: String,
    nm_pasien: Option<String>,
    nm_dokter: Option<String>,
    kd_kamar: String,
    tgl_masuk: Date,
    jam_masuk: Time,
    tgl_keluar: Option<Date>,
    jam_keluar: Option<Time>,
    stts_pulang: String,
}

#[derive(Debug, Validate, Deserialize)]
struct Paginator {
    #[validate(range(min = 1, max = 200))]
    page_size: Option<usize>,

    #[validate(range(min = 1, max = 10_000))]
    page_no: Option<usize>,
}

fn validate_filter_date_range(filter: &Filter) -> Result<(), ValidationError> {
    if let (Some(start), Some(end)) = (filter.in_date_start, filter.in_date_end) {
        if end < start {
            return Err(ValidationError::new(
                "in_date_end must be on or after in_date_start",
            ));
        }
    }

    if let (Some(start), Some(end)) = (filter.out_date_start, filter.out_date_end) {
        if end < start {
            return Err(ValidationError::new(
                "out_date_end must be on or after out_date_start",
            ));
        }
    }

    Ok(())
}

#[derive(Debug, Validate, Deserialize)]
#[validate(schema(function = "validate_filter_date_range"))]
struct Filter {
    q: Option<String>,
    active_only: Option<bool>,
    in_date_start: Option<Date>,
    in_date_end: Option<Date>,
    out_date_start: Option<Date>,
    out_date_end: Option<Date>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum SortField {
    #[default]
    Id,
    Name,
    MedicalRecord,
    BedCode,
    InDate,
    OutDate,
}

impl SortField {
    fn column(&self) -> String {
        match self {
            Self::Id => "rp.no_rawat".into(),
            Self::Name => "p.nm_pasien".into(),
            Self::MedicalRecord => "p.no_rkm_medis".into(),
            Self::BedCode => "ki.kd_kamar".into(),
            Self::InDate => "ki.tgl_masuk".into(),
            Self::OutDate => "ki.tgl_keluar".into(),
        }
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum SortDirection {
    Asc,
    #[default]
    Desc,
}

#[derive(Debug, Validate, Deserialize)]
struct Sort {
    sort_by: Option<SortField>,
    order: Option<SortDirection>,
}

#[axum::debug_handler]
async fn get_all(
    State(state): State<AppState>,
    Valid(Query(paginator)): Valid<Query<Paginator>>,
    Valid(Query(filter)): Valid<Query<Filter>>,
    Valid(Query(sort)): Valid<Query<Sort>>,
) -> Result<impl IntoResponse, AppError> {
    let active_only = filter.active_only.unwrap_or(false);
    info!("active_only : {active_only}");

    let mut qb: QueryBuilder<MySql> = QueryBuilder::new(
        "select
        rp.no_rawat,
        p.no_rkm_medis,
        p.nm_pasien,
        ki.kd_kamar,
        ki.tgl_masuk,
        ki.jam_masuk,
        cast(nullif(ki.tgl_keluar, '0000-00-00') as date) as tgl_keluar,
        cast(nullif(ki.jam_keluar, '00:00:00') as time) as jam_keluar,
        ki.stts_pulang,
        d.nm_dokter,
        REPLACE(
            REPLACE(
                TRIM(TRAILING '=' FROM TO_BASE64(rp.no_rawat)),
                '+', '-'
            ),
            '/', '_'
        ) AS no_rawat_encoded
        from reg_periksa rp
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        inner join kamar_inap ki on rp.no_rawat = ki.no_rawat
        inner join dokter d on d.kd_dokter = rp.kd_dokter
        where rp.status_lanjut = 'Ranap' ",
    );

    let mut count_qb: QueryBuilder<MySql> = QueryBuilder::new(
        "select
        count(*)
        from reg_periksa rp
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        inner join kamar_inap ki on rp.no_rawat = ki.no_rawat
        where rp.status_lanjut = 'Ranap'",
    );

    let apply_filters = |qb: &mut QueryBuilder<MySql>, with_sort: bool| {
        if active_only {
            qb.push(" and (ki.tgl_keluar is null or ki.tgl_keluar = '0000-00-00') ");
        } else {
            if let (Some(in_date_start), Some(in_date_end)) =
                (filter.in_date_start, filter.in_date_end)
            {
                qb.push(" and ki.tgl_masuk between ");
                qb.push_bind(in_date_start);
                qb.push(" and ");
                qb.push_bind(in_date_end);
            } else if let (Some(out_date_start), Some(out_date_end)) =
                (filter.out_date_start, filter.out_date_end)
            {
                qb.push(" and ki.tgl_keluar between ");
                qb.push_bind(out_date_start);
                qb.push(" and ");
                qb.push_bind(out_date_end);
            }
        }

        fn escape_like(input: &str) -> String {
            input
                .replace("\\", "\\\\")
                .replace("%", "\\%")
                .replace("_", "\\_")
        }

        if let Some(q) = filter
            .q
            .as_ref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            let pattern = format!("%{}%", escape_like(q));
            let columns = [
                "rp.no_rawat",
                "p.no_rkm_medis",
                "p.nm_pasien",
                "ki.kd_kamar",
                "ki.stts_pulang",
            ];

            qb.push(" and (");
            for (i, col) in columns.iter().enumerate() {
                if i > 0 {
                    qb.push(" or ");
                }

                qb.push(format!("{col} like "));
                qb.push_bind(&pattern);
                qb.push(r" escape '\\' ");
            }
            qb.push(")");
        }

        if with_sort {
            if let Some(sort_by) = sort.sort_by.as_ref() {
                let order = match sort.order.as_ref().unwrap_or(&SortDirection::Desc) {
                    SortDirection::Asc => "asc",
                    SortDirection::Desc => "desc",
                };

                let sort_by = sort_by.column();
                qb.push(format!(" order by {sort_by} {order}"));
            }
        }
    };

    apply_filters(&mut qb, true);
    apply_filters(&mut count_qb, false);

    let page_size = paginator.page_size.unwrap_or(50);
    let page_no = paginator.page_no.unwrap_or(1);
    let offset = (page_no - 1) * page_size;

    qb.push(format!(" limit {page_size} offset {offset}"));

    let query = qb.build_query_as::<InpatientList>();
    let count_query = count_qb.build_query_scalar::<i64>();

    let (rows, total) =
        tokio::try_join!(query.fetch_all(&state.db), count_query.fetch_one(&state.db))?;

    let json = serde_json::to_value(&rows)?;
    let total_items = usize::try_from(total).unwrap_or(0);
    let total_pages = total_items.div_ceil(page_size);
    let meta = Metadata {
        page: page_no,
        page_size,
        total_items,
        total_pages,
        has_next: page_no < total_pages,
        has_prev: page_no > 1 && total_pages > 0,
    };

    Ok(ApiResponse::ok(json, Some(meta), None))
}
