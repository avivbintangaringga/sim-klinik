create table if not exists claims (
    no_rawat varchar(17) primary key not null,
    fkpp blob default null,
    surat_pernyataan blob default null,
    bukti_pelayanan blob default null,
    constraint fk_fkpp foreign key (fkpp) references uploads (id) on delete cascade on update cascade,
    constraint fk_surat_pernyataan foreign key (surat_pernyataan) references uploads (id) on delete cascade on update cascade,
    constraint fk_bukti_pelayanan foreign key (bukti_pelayanan) references uploads (id) on delete cascade on update cascade
);
