create table if not exists claims (
    id          blob primary key not null,
    no_rawat    varchar(17) not null,
    type        text not null
        check (type in ('primary_claim', 'service_statement', 'service_proof', 'lab_result')),
    upload_id   blob not null,
    foreign key (upload_id) references uploads(id) on update cascade on delete cascade
);

create unique index claim_type_singleton
    on claims(no_rawat, type)
    where type in ('primary_claim', 'service_statement', 'service_proof');
