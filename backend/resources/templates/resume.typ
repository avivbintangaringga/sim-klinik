#import sys: inputs
#set page(paper: "a4", margin: 1.5cm)
#set text(font: "Liberation Serif", size: 11pt)

#let data = (
  patient: (
    name: "Aviv Bintang Aringga",
    age: "24 Th",
    gender: "Laki-laki",
    date-of-birth: "20 Januari 2002",
    job: "Karyawan Swasta",
    address: "Sawahan 5 RT 01 / RW 05, Jatiayu, Karangmojo, Gunungkidul, Daerah Istimewa Yogyakarta",
    mr-no: "103024",
  ),
  meta: (
    room: "Syifa 2",
    doctor: "dr. Strange",
    in-date: "2026-12-19",
    out-date: "2026-12-21",
  ),
  resume: (
    diagnosa-awal: "data diagnosa awal",
    keluhan-utama: "data keluhan utama",
    alasan: "data alasan masuk rawat",
    pemeriksaan-fisik: "data pemeriksaan fisik",
    jalannya-penyakit: "data jalannya penyakit",
    pemeriksaan-penunjang: "data pemeriksaan penunjang",
    hasil-laborat: "data hasil laborat",
    tindakan-dan-operasi: "data tindakan dan operasi",
    obat-di-rs: "data obat di rs",
    diagnosa-utama: "data diagnosa utama",
    diagnosa-sekunder: "data diagnosa sekunder 1",
    diagnosa-sekunder2: "data diagnosa sekunder 2",
    diagnosa-sekunder3: "data diagnosa sekunder 3",
    diagnosa-sekunder4: "data diagnosa sekunder 4",
    prosedur-utama: "data prosedur utama",
    prosedur-sekunder: "data prosedur sekunder 1",
    prosedur-sekunder2: "data prosedur sekunder 2",
    prosedur-sekunder3: "data prosedur sekunder 3",
    alergi: "data alergi",
    diet: "data diet",
    lab-belum: "data lab belum",
    edukasi: "data edukasi",
    kd-diagnosa-utama: "A.01",
    kd-diagnosa-sekunder: "B.01",
    kd-diagnosa-sekunder2: "B.02",
    kd-diagnosa-sekunder3: "B.03",
    kd-diagnosa-sekunder4: "B.04",
    kd-prosedur-utama: "C.01",
    kd-prosedur-sekunder: "D.01",
    kd-prosedur-sekunder2: "D.02",
    kd-prosedur-sekunder3: "D.03",
    keadaan: "data keadaan pulang",
    ket-keadaan: "data ket keadaan",
    dilanjutkan: "data dilanjutkan",
    ket-dilanjutkan: "data ket dilanjutkan",
    cara-keluar: "data cara keluar",
    ket-cara-keluar: "data ket cara keluar",
    obat-pulang: "data obat pulang",
    kontrol: "data tanggal kontrol"
  ),
  ..sys.inputs
)

#include "header.typ"

#align(center)[
  #set text(size: 12pt)
  #v(-5pt)
  *RESUME MEDIS PASIEN*
  #v(-5pt)
]

#line(length: 100%)

#let name-value(name, value, name-width: 1fr, value-width: 3fr) = {
  stack(dir: ltr)[
    #box(width: name-width, name):
    #box(width: value-width, value)
  ]
}

#let indented(name, content) = [   
  #name :\
  #h(10pt)
  #box(content)\
  \
]

#grid(
  columns: (0.58fr, 0.02fr, 0.4fr)
)[
  #set par(spacing: 6pt)
  #name-value([Nama], data.patient.name, )
  #name-value([Umur], data.patient.age)
  #name-value([Tanggal Lahir], data.patient.date-of-birth)
  #name-value([Pekerjaan], data.patient.job)
  #name-value([Alamat], data.patient.address)
][][
  #set par(spacing: 6pt)
  #name-value([No. Rekam Medis], data.patient.mr-no, name-width: 3fr)
  #name-value([Ruang], data.meta.room, name-width: 3fr)
  #name-value([Jenis kelamin], data.patient.gender, name-width: 3fr)
  #name-value([Tanggal Masuk], data.meta.in-date, name-width: 3fr)
  #name-value([Tanggal Keluar], data.meta.out-date, name-width: 3fr)
]

#line(length: 100%)
#set par(leading: 1em, spacing: 0.7em)

#name-value("Diagnosa Awal Masuk", data.resume.diagnosa-awal)
#name-value("Alasan Masuk Dirawat", data.resume.alasan)
#indented("Keluhan Utama Riwayat Penyakit", data.resume.keluhan-utama)
#indented("Pemeriksaan Fisik", data.resume.pemeriksaan-fisik)
#indented("Jalannya Penyakit Selama Perawatan", data.resume.jalannya-penyakit)
#indented("Pemeriksaan Penunjang Radiologi Terpenting", data.resume.pemeriksaan-penunjang)
#indented("Pemeriksaan Penunjang Laboratiorium Terpenting", data.resume.hasil-laborat)
#indented("Tindakan/Operasi Selama Perawatan", data.resume.tindakan-dan-operasi)
#indented("Obat-obatan Selama Perawatan", data.resume.obat-di-rs)

#let diagnosa(title, separator: ":", leading: "-", value, icd: "") = [
  #grid(
    columns: (150pt, 6pt, 1fr, 60pt)
  )[
    #h(10pt)
    #leading
    #title
  ][
    #separator
  ][
    #value
  ][
    #align(center)[
      (#box(width: 60pt, align(center, icd)))
    ]
  ]
]

#grid(
  columns: (1fr, 60pt)
)[
  Diagnosa Akhir:
][
  #align(center, "Kode ICD")
]

#diagnosa(
  "Diagnosa Utama", 
  data.resume.diagnosa-utama, 
  icd: data.resume.kd-diagnosa-utama
)
#diagnosa(
  "Diagnosa Sekunder", 
  "1. " + data.resume.diagnosa-sekunder, 
  icd: data.resume.kd-diagnosa-sekunder
)
#diagnosa(
  "", 
  "2. " + data.resume.diagnosa-sekunder2, 
  leading: "", 
  separator: "", 
  icd: data.resume.kd-diagnosa-sekunder2
)
#diagnosa(
  "", 
  "3. " + data.resume.diagnosa-sekunder3, 
  leading: "", 
  separator: "",
  icd: data.resume.kd-diagnosa-sekunder3
)
#diagnosa(
  "", 
  "4. " + data.resume.diagnosa-sekunder4, 
  leading: "", 
  separator: "",
  icd: data.resume.kd-diagnosa-sekunder4
)
#diagnosa(
  "Prosedur / Tindakan Utama", 
  data.resume.prosedur-utama, 
  icd: data.resume.kd-prosedur-utama
)
#diagnosa(
  "Prosedur / Tindakan Sekunder", 
  "1. " + data.resume.prosedur-sekunder, 
  icd: data.resume.kd-prosedur-sekunder
)
#diagnosa(
  "", 
  "2. " + data.resume.prosedur-sekunder2, 
  leading: "", 
  separator: "", 
  icd: data.resume.kd-prosedur-sekunder2
)
#diagnosa(
  "", 
  "3. " + data.resume.prosedur-sekunder3, 
  leading: "", 
  separator: "", 
  icd: data.resume.kd-prosedur-sekunder3
)

\
#name-value("Alergi / Reaksi Obat", data.resume.alergi, name-width: 30%)
#indented("Diet Selama Perawatan", data.resume.diet)
#indented("Hasil Lab Yang Belum Selesai (Pending)",data.resume.lab-belum)
#indented("Instruksi / Anjuran dan Edukasi (Follow Up)", data.resume.edukasi)
#grid(
  columns: (1fr, 1fr)
)[
  #name-value(
    "Keadaan Pulang",
    data.resume.keadaan + if data.resume.ket-keadaan != "" { ", " + data.resume.ket-keadaan },
    name-width: 30%)
  #name-value(
    "Dilanjutkan",
    data.resume.dilanjutkan + if data.resume.ket-dilanjutkan != "" { ", " + data.resume.ket-dilanjutkan },
    name-width: 30%)
  #indented("Obat-obatan waktu pulang", data.resume.obat-pulang)
][
  #name-value(
    "Cara Keluar",
    data.resume.cara-keluar + if data.resume.ket-cara-keluar != "" { ", " + data.resume.ket-cara-keluar },
    name-width: 30%
)
  #name-value("Tanggal Kontrol", data.resume.kontrol, name-width: 30%)
]

#import "@preview/tiaoma:0.4.0"
#align(end)[
  #box(width: 30%)[
    #align(center)[
      Dokter Penanggungjawab\
      #tiaoma.qrcode(
        "Ditandatangani secara digital oleh " + data.meta.doctor + " pada " + data.meta.out-date,
        height: 2cm,
        
      )\
      #data.meta.doctor
    ]
  ]
]