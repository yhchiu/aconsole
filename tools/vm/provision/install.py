"""Render the optional Windows PE UserData fragment only with explicit consent."""

from pathlib import Path
from xml.etree import ElementTree as ET

from common import require


def answer(accept):
    require(accept is True, "terms")
    ns = "urn:schemas-microsoft-com:unattend"
    ET.register_namespace("", ns)
    xml = ET.parse(Path(__file__).with_name("unattend.xml"))
    ET.SubElement(xml.find(".//{*}UserData"), "{" + ns + "}AcceptEula").text = "true"
    return ET.tostring(xml.getroot(), encoding="utf-8", xml_declaration=True)


if __name__ == "__main__":
    import argparse

    p = argparse.ArgumentParser(
        description="Create an optional answer file in an empty staging directory"
    )
    p.add_argument("--accept-eula", action="store_true", required=True)
    p.add_argument("output", type=Path)
    a = p.parse_args()
    with a.output.open("xb") as f:
        f.write(answer(a.accept_eula))
