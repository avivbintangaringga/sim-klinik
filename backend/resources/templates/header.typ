#import sys: inputs

#let data = (
  hospital: (
    name: "Klinik Pratama Rawat Inap Mitra 2",
    logo: "logo.png",
    address: "Jl. Karangmojo - Ponjong KM 1, Karangmojo, Gunungkidul, Yogyakarta",
    email: "klinikmitra2@gmail.com",
    phone: "081233455677"
  ),
  ..sys.inputs
)

#grid(
  columns: (10%, 1fr)
)[
  #image(data.hospital.logo)
][
  #align(center + horizon)[
    #h(0.5em)
    #[
      #set text(size: 17pt)
      #upper[
        *#data.hospital.name*
      ]\
    ]
    #data.hospital.address\
    Email: #data.hospital.email | Telp: #data.hospital.phone
  ]
]

#line(length: 100%, stroke: 2pt)
