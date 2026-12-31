create table if not exists uploads(
    id              blob primary key not null,
    name            text not null,
    original_name   text not null
) without rowid;
