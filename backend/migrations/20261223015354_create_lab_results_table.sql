create table if not exists lab_results (
    id integer primary key autoincrement,
    no_rawat varchar(17) not null,
    upload_id blob not null,
    constraint fk_no_rawat foreign key (no_rawat) references claims (no_rawat) on delete cascade on update cascade,
    constraint fk_upload_id foreign key (upload_id) references uploads (id) on delete cascade on update cascade
);
