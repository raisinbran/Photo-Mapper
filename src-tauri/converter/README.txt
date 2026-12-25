DWG converter

Photo Mapper reads a DWG drawing by running dwg2dxf, a separate program from GNU LibreDWG, and
then reading the DXF it writes. dwg2dxf is free software under the GNU General Public License,
version 3 or later, with no warranty. It is not part of Photo Mapper.

A build with the converter holds these files in this folder:

  dwg2dxf (dwg2dxf.exe on Windows)  the converter
  COPYING                           the licence
  libredwg-<version>.tar.xz         the complete source the converter was built from
  build_dwg_converter.py            the script that built it, unchanged source, static link

Make them with: python3 tools/build_dwg_converter.py
