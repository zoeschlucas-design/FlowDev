import SwiftUI
import FlowKit

/// Example SwiftUI playground demonstrating Flow running natively on iOS / iPadOS.
public struct FlowPlaygroundView: View {
    @State private var source: String = """
    Say "Hello from Flow on iOS!"
    Set total to 6 times 7
    Say "Answer: " followed by total
    """
    @State private var output: String = ""
    @State private var bytecodeSize: Int? = nil
    @State private var errorMessage: String? = nil

    public init() {}

    public var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    Text("Flow Runtime v\(FlowEngine.version)")
                        .font(.caption.monospaced())
                        .foregroundStyle(.secondary)
                    Spacer()
                    if let size = bytecodeSize {
                        Text("FlowB: \(size) bytes")
                            .font(.caption.monospaced())
                            .foregroundStyle(.blue)
                    }
                }

                TextEditor(text: $source)
                    .font(.system(.body, design: .monospaced))
                    .frame(minHeight: 160)
                    .padding(8)
                    .background(Color(.secondarySystemBackground))
                    .clipShape(RoundedRectangle(cornerRadius: 10))

                HStack(spacing: 12) {
                    Button("Run Source") {
                        runSource()
                    }
                    .buttonStyle(.borderedProminent)

                    Button("Compile & Run FlowB") {
                        compileAndRunBytecode()
                    }
                    .buttonStyle(.bordered)
                }

                if let errorMessage {
                    Text(errorMessage)
                        .font(.footnote.monospaced())
                        .foregroundStyle(.red)
                        .padding(10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.red.opacity(0.1))
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                }

                Text("Output")
                    .font(.headline)

                ScrollView {
                    Text(output.isEmpty ? "(no output yet)" : output)
                        .font(.system(.body, design: .monospaced))
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(10)
                }
                .frame(maxHeight: .infinity)
                .background(Color(.secondarySystemBackground))
                .clipShape(RoundedRectangle(cornerRadius: 10))
            }
            .padding()
            .navigationTitle("FlowKit Demo")
        }
    }

    private func runSource() {
        do {
            let engine = try FlowEngine()
            output = try engine.eval(source)
            bytecodeSize = nil
            errorMessage = nil
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func compileAndRunBytecode() {
        do {
            let engine = try FlowEngine()
            let image = try engine.compile(source)
            bytecodeSize = image.count
            output = try engine.runBytecode(image)
            errorMessage = nil
        } catch {
            errorMessage = error.localizedDescription
        }
    }
}

#if canImport(UIKit)
@main
struct FlowSwiftUIDemoApp: App {
    var body: some Scene {
        WindowGroup {
            FlowPlaygroundView()
        }
    }
}
#endif
