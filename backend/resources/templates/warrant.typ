#import sys: inputs
#set page(paper: "a4", margin: 2cm)
#set text(font: "Liberation Serif", size: 11pt)

#let data = (
  patient: (
    name: "Aviv Bintang Aringga",
    age: "24 Th",
    gender: "Laki-laki",
    date-of-birth: "20 Januari 2002",
    address: "Sawahan 5 RT 01 / RW 05, Jatiayu, Karangmojo, Gunungkidul, Daerah Istimewa Yogyakarta",
  ),
  hospital: (
    name: "Klinik Pratama Rawat Inap Mitra 2",
    logo: "logo.png",
    region: "Gunungkidul",
    address: "Jl. Karangmojo - Ponjong KM 1, Karangmojo, Gunungkidul, Yogyakarta",
    email: "klinikmitra2@gmail.com",
    phone: "081233455677"
  ),
  meta: (
    doctor: "dr. Strange",
    in-date: "19 Januari 2026",
    diagnose: "nausea and vomiting",
  ),
  ..sys.inputs
)

#include "header.typ"
#let name-value(name, value, name-width: 1fr, value-width: 3fr) = {
  stack(dir: ltr)[
    #h(2em)
    #box(width: name-width, name):
    #box(width: value-width, value)
  ]
}

#align(center)[
  #set text(size: 12pt)
  *SURAT PERINTAH RAWAT INAP*
]

#h(2em) Yang bertandatangan di bawah ini, Dokter #data.hospital.name, dengan ini memerintahkan kepada:

#name-value("Nama", data.patient.name)
#name-value("Jenis kelamin", data.patient.gender)
#name-value("Tanggal lahir", data.patient.date-of-birth)
#name-value("Umur", data.patient.age)
#name-value("Alamat", data.patient.address)
#name-value("Diagnosa", data.meta.diagnose)
Untuk menjalani rawat inap di #data.hospital.name.\
Demikian surat ini dibuat untuk dapat dipergunakan sebagaimana mestinya.


#import "@preview/tiaoma:0.4.0"
#align(end)[
  #box(width: 30%)[
    #align(center)[
      #data.hospital.region, #data.meta.in-date\
      Dokter yang memeriksa,\
      #tiaoma.qrcode(
        "Ditandatangani secara digital oleh " + data.meta.doctor + " pada " + data.meta.in-date,
        height: 2cm,

      )\
      #data.meta.doctor
    ]
  ]
]
