#import sys: inputs
#set page(paper: "a4", margin: 1.5cm)
#set text(font: "Liberation Serif", size: 11pt)


#let data = (
  patient: (
    name: "Aviv Bintang Aringga",
    age: "24 Th",
    gender: "Laki-laki",
    date-of-birth: "20 Januari 2002",
    mr-no: "103024",
  ),
  meta: (
    room: "Syifa 2",
  ),
  examinations: (
    (
      datetime: "2026-12-19 23:34:33",
      examination: "S:\nsubjek\n\nO:\nobjek\n\nA:\nasesmen",
      medication: "P:\nplan",
      doctor: "dr. Stephen Strange"
    ),
    (
      datetime: "2026-12-20 23:34:33",
      examination: "S:\nsubjek\n\nO:\nobjek\n\nA:\nasesmen",
      medication: "P:\nplan this is a long text that will be a plan\nand this is the second line of it",
      doctor: "dr. Stephen Strange"
    ),
    (
      datetime: "2026-12-21 23:34:33",
      examination: "S:\nsubjek\n\nO:\nobjek\n\nA:\nasesmen",
      medication: "P:\nplan",
      doctor: "dr. Stephen Strange"
    ),
  ),
  ..sys.inputs
)

#include "header.typ"

#align(center)[
  #set text(size: 12pt)
  #v(-5pt)
  *CATATAN PEMERIKSAAN DOKTER*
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
  columns: (0.55fr, 0.02fr, 0.43fr)
)[
  #set par(spacing: 6pt)
  #name-value([Nama], data.patient.name, )
  #name-value([Umur], data.patient.age)
  #name-value([Jenis kelamin], data.patient.gender)
][][
  #set par(spacing: 6pt)
  #name-value([Tanggal Lahir], data.patient.date-of-birth, name-width: 3fr)
  #name-value([No. Rekam Medis], data.patient.mr-no, name-width: 3fr)
  #name-value([Ruang], data.meta.room, name-width: 3fr)
]

#line(length: 100%)

#import "@preview/tiaoma:0.4.0"

#show table.cell.where(y: 0): set align(center + horizon)
#table(
  columns: (100pt, 1fr, 1fr, 100pt),
  inset: 5pt,
  fill: (x, y) => if y == 0 { rgb("#dddddd") },
  table.header(
    [*Tanggal / Jam*],
    [*Pemeriksaan / Instruksi Dokter*],
    [*Pengobatan*],
    [*Tanda Tangan Dokter*]
  ),
  ..for (datetime, examination, medication, doctor) in data.examinations {
    (
      [
        #align(center, datetime)
      ],
      examination,
      medication,
      [
        #align(center + horizon)[
          #tiaoma.qrcode(
            "Ditandatangani secara digital oleh " + doctor + " pada " + datetime,
            height: 2cm
          )\
          #doctor
        ]
      ]
    )
  }
)
