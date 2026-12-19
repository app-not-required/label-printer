import Foundation
import CoreBluetooth

let arguments = Array(CommandLine.arguments.dropFirst())
var mode = arguments.first ?? "help"
let usage = """
./label inspect
./label status
./label preview "Text"                  (40x14)
./label print "Text"                    (40x14)
./label preview STOCK "Text" [offset-mm]
./label print STOCK "Text" [offset-mm]
STOCK is continuous, 22x14, 30x14, 30x15, 40x12, 40x14 or 50x14 (length x width in mm).
Optional horizontal offset in mm. Negative moves left, positive moves right.
"""
let id = ProcessInfo.processInfo.environment["HP6_ID"] ?? ""

final class Probe: NSObject, CBCentralManagerDelegate, CBPeripheralDelegate {
    var central: CBCentralManager!
    var target: CBPeripheral?
    #if MAC_HELPER
    private var nearby: [UUID: (String, CBPeripheral)] = [:]
    private var selecting = false
    #endif
    var pending = 0
    var output: CBCharacteristic?

    var commands: [Packet] = []
    private var decoder = Decoder()
    private var chunks: [Data] = []
    private var awaitingStatus = false
    private var writing = false
    private var sent = false
    private var sawPrinting = false
    private var finalChunkInFlight = false
    private var completed = false

    func start() {
        central = CBCentralManager(delegate: self, queue: nil)
    }

    func finish(_ message: String, _ status: Int32 = 1) -> Never {
        print((status == 0 ? "OK " : "Error: ") + message)
        if writing && status != 0 { print("Check the physical label before retrying. Some data may have reached the printer.") }
        if let target { central.cancelPeripheralConnection(target) }
        #if MAC_HELPER
        helperResult(message, failed: status != 0, possiblySent: writing)
        #endif
        exit(status)
    }

    func centralManagerDidUpdateState(_ central: CBCentralManager) {
        switch central.state {
        case .poweredOn:
            print("Searching for HP6-C…")
            central.scanForPeripherals(withServices: nil)
            DispatchQueue.main.asyncAfter(deadline: .now()+15) { [self] in
                #if MAC_HELPER
                if selecting { return }
                #endif
                if target == nil { finish("No printer found. Turn it on and disconnect other apps.") }
            }
        case .unknown, .resetting: break
        case .unauthorized: finish("Allow LabelProbe in System Settings > Privacy & Security > Bluetooth.")
        default: finish("Bluetooth unavailable. Check Bluetooth settings.")
        }
    }

    func centralManager(_ central: CBCentralManager, didDiscover peripheral: CBPeripheral,
                        advertisementData: [String: Any], rssi RSSI: NSNumber) {
        let name = advertisementData[CBAdvertisementDataLocalNameKey] as? String ?? peripheral.name
        guard let name, ["HP6-C","HP-6"].contains(name), target == nil,
              id.isEmpty || peripheral.identifier.uuidString == id.uppercased() else { return }
        #if MAC_HELPER
        nearby[peripheral.identifier] = (name, peripheral)
        guard !selecting else { return }
        selecting = true
        DispatchQueue.main.asyncAfter(deadline: .now()+2) { [self] in
            central.stopScan()
            let choices = nearby.values.sorted { $0.1.identifier.uuidString < $1.1.identifier.uuidString }
            let labels = choices.map { "\($0.0) · \($0.1.identifier.uuidString.suffix(6))" }
            let index = choosePrinter(labels)
            attach(choices[index].1)
        }
        #else
        guard name == "HP6-C" || !id.isEmpty else { return }
        if mode == "inspect" {
            let manufacturer = advertisementData[CBAdvertisementDataManufacturerDataKey] as? Data ?? Data()
            let services = advertisementData[CBAdvertisementDataServiceUUIDsKey] as? [CBUUID] ?? []
            let data = advertisementData[CBAdvertisementDataServiceDataKey] as? [CBUUID:Data] ?? [:]
            print("Local name", name, "Advertised services", services, "Service data keys", Array(data.keys))
            print("Manufacturer data bytes", manufacturer.count, "Prefix", manufacturer.prefix(2).map { String(format:"%02X",$0) }.joined())
        }
        print(name, RSSI, "dBm", peripheral.identifier)
        central.stopScan()
        attach(peripheral)
        #endif
    }

    private func attach(_ peripheral: CBPeripheral) {
        target = peripheral
        peripheral.delegate = self
        central.connect(peripheral)
    }

    func centralManager(_ central: CBCentralManager, didFailToConnect peripheral: CBPeripheral, error: Error?) {
        finish(error?.localizedDescription ?? "Connection failed")
    }

    func centralManager(_ central: CBCentralManager, didDisconnectPeripheral peripheral: CBPeripheral, error: Error?) {
        finish(error?.localizedDescription ?? "Printer disconnected")
    }

    func centralManager(_ central: CBCentralManager, didConnect peripheral: CBPeripheral) {
        print("Connected. Maximum write sizes", peripheral.maximumWriteValueLength(for: .withResponse),
              "with response,", peripheral.maximumWriteValueLength(for: .withoutResponse), "without response")
        peripheral.discoverServices(nil)
    }

    func peripheral(_ peripheral: CBPeripheral, didDiscoverServices error: Error?) {
        if let error { finish(error.localizedDescription) }
        guard let services = peripheral.services, !services.isEmpty else { finish("No services") }
        pending = services.count
        for service in services { peripheral.discoverCharacteristics(nil, for: service) }
    }

    func peripheral(_ peripheral: CBPeripheral, didDiscoverCharacteristicsFor service: CBService, error: Error?) {
        if let error { finish(error.localizedDescription) }
        for item in service.characteristics ?? [] {
            let properties: [(CBCharacteristicProperties, String)] = [
                (.read,"read"), (.write,"write"), (.writeWithoutResponse,"writeWithoutResponse"),
                (.notify,"notify"), (.indicate,"indicate")
            ]
            print(service.uuid.uuidString, item.uuid.uuidString,
                  properties.filter { item.properties.contains($0.0) }.map { $0.1 }.joined(separator: ", "))
        }
        pending -= 1
        guard pending == 0 else { return }
        if mode == "inspect" { finish("Inspection complete", 0) }
        let channel = peripheral.services?.first { $0.uuid.uuidString == "FF00" }?.characteristics ?? []
        output = channel.first { $0.uuid.uuidString == "FF02" }
        let inputs = channel.filter { $0.uuid.uuidString == "FF01" }
        guard output?.properties.contains(.write) == true, !inputs.isEmpty else { finish("Missing HP6-C channel") }
        pending = inputs.count
        for item in inputs { peripheral.setNotifyValue(true, for: item) }
    }

    func peripheral(_ peripheral: CBPeripheral, didUpdateNotificationStateFor item: CBCharacteristic, error: Error?) {
        if let error { finish(error.localizedDescription) }
        pending -= 1
        if pending == 0, let output {
            awaitingStatus = true
            peripheral.writeValue(Data(Packet(0x10).encoded(sequence: 1)), for: output, type: .withResponse)
            DispatchQueue.main.asyncAfter(deadline: .now()+5) { [self] in
                if awaitingStatus { finish("No valid HP6-C status received. No print job sent.") }
            }
        }
    }

    private func sendNext() {
        guard let output, let target else { finish("Printer connection lost") }
        guard !chunks.isEmpty else {
            sent = true
            print("All writes acknowledged.")
            if completed { finish("Printer reported completion.", 0) }
            DispatchQueue.main.asyncAfter(deadline: .now()+10) { [self] in
                finish("Label sent. No completion signal received.")
            }
            return
        }
        let data = chunks.removeFirst()
        finalChunkInFlight = chunks.isEmpty
        target.writeValue(data, for: output, type: .withResponse)
    }

    func peripheral(_ peripheral: CBPeripheral, didWriteValueFor item: CBCharacteristic, error: Error?) {
        if let error { finish(error.localizedDescription) }
        if writing && !sent && !awaitingQueryAck { sendNext() }
        awaitingQueryAck = false
    }

    private var awaitingQueryAck = true

    func peripheral(_ peripheral: CBPeripheral, didUpdateValueFor item: CBCharacteristic, error: Error?) {
        if let error { finish(error.localizedDescription) }
        guard item.uuid.uuidString == "FF01", let value = item.value else { return }
        for packet in decoder.receive(value) {
            guard let status = Status(packet) else { continue }
            print(String(format: "Status %02X", packet.command), status.description)
            if awaitingStatus {
                awaitingStatus = false
                if mode == "status" { finish(status.description, 0) }
                guard status.problems.isEmpty, !status.printing else { finish("Printer is not ready.") }
                // Stay within one ATT packet per write. Wait for the ACK before continuing.
                let limit = min(20, peripheral.maximumWriteValueLength(for: .withoutResponse))
                guard limit > 0 else { finish("Invalid Bluetooth packet size.") }
                for (i, command) in commands.enumerated() {
                    let bytes = command.encoded(sequence: i + 2)
                    for start in stride(from: 0, to: bytes.count, by: limit) {
                        chunks.append(Data(bytes[start..<min(start + limit, bytes.count)]))
                    }
                }
                print("Sending one label in \(chunks.count) writes…")
                writing = true
                sendNext()
            } else if writing {
                guard status.problems.isEmpty else { finish(status.description) }
                if status.printing { sawPrinting = true }
                if finalChunkInFlight && (packet.command == 0x81 || (sawPrinting && !status.printing)) {
                    completed = true
                    if sent { finish("Printer reported completion.", 0) }
                }
            }
        }
    }
}

setbuf(stdout, nil)
let probe = Probe()
#if MAC_HELPER
startHelper()
#else
switch mode {
case "help", "--help":
    print(usage)
    exit(0)
case "inspect", "status":
    guard arguments.count == 1 else { probe.finish(usage) }
case "preview", "print":
    let fields = arguments.count == 2 ? ["40x14", arguments[1]] : Array(arguments.dropFirst())
    guard (2...3).contains(fields.count), let stock = Stock(fields[0]),
          let offset = Double(fields.count == 3 ? fields[2] : "0"), offset.isFinite
    else { probe.finish(usage) }
    do {
        let preview = mode == "preview" ? URL(fileURLWithPath: ".build/preview.png") : nil
        let raster = try render(fields[1], on: stock, preview: preview, offsetMM: offset)
        if let preview { probe.finish(preview.path, 0) }
        probe.commands = stock.job(raster)
    } catch let error as RenderError {
        probe.finish(error.rawValue)
    } catch { probe.finish(error.localizedDescription) }
default: probe.finish(usage)
}
probe.start()
DispatchQueue.main.asyncAfter(deadline: .now()+45) { probe.finish("Timed out") }
RunLoop.main.run()
#endif
