import Foundation
import CFlowRuntime

/// Errors surfaced by the embedded Flow runtime.
public enum FlowError: Error, LocalizedError, Equatable {
    case initializationFailed
    case runtimeError(code: Int32, message: String)

    public var errorDescription: String? {
        switch self {
        case .initializationFailed:
            return "Failed to initialize the Flow runtime."
        case let .runtimeError(code, message):
            return message.isEmpty ? "Flow runtime error (code \(code))" : message
        }
    }
}

/// Idiomatic Swift wrapper around the thread-safe Flow C-ABI runtime.
///
/// Each `FlowEngine` owns an opaque `FlowRuntime*` handle and releases it
/// automatically in `deinit`.
public final class FlowEngine: @unchecked Sendable {
    private var handle: OpaquePointer?

    /// Returns the embedded Flow runtime version (for example, `"1.0.0"`).
    public static var version: String {
        guard let ptr = flow_runtime_version() else {
            return "unknown"
        }
        return String(cString: ptr)
    }

    /// Creates a new isolated Flow runtime instance.
    public init() throws {
        guard let rt = flow_runtime_create() else {
            throw FlowError.initializationFailed
        }
        self.handle = rt
    }

    deinit {
        if let rt = handle {
            flow_runtime_destroy(rt)
            handle = nil
        }
    }

    /// Compiles and executes Flow source code, returning captured stdout.
    public func eval(_ source: String) throws -> String {
        guard let rt = handle else {
            throw FlowError.initializationFailed
        }
        var outPtr: UnsafeMutablePointer<CChar>? = nil
        let status = source.withCString { cSource in
            flow_runtime_eval_source(rt, cSource, &outPtr)
        }
        defer {
            if let ptr = outPtr {
                flow_runtime_free_string(ptr)
            }
        }
        guard status == FLOW_OK else {
            throw FlowError.runtimeError(code: status, message: lastError(rt))
        }
        guard let ptr = outPtr else {
            return ""
        }
        return String(cString: ptr)
    }

    /// Compiles Flow source code into a standalone FlowB bytecode image.
    public func compile(_ source: String) throws -> Data {
        guard let rt = handle else {
            throw FlowError.initializationFailed
        }
        var outBytes: UnsafeMutablePointer<UInt8>? = nil
        var outLen: Int = 0
        let status = source.withCString { cSource in
            flow_runtime_compile_bytecode(rt, cSource, &outBytes, &outLen)
        }
        defer {
            if let ptr = outBytes {
                flow_runtime_free_bytes(ptr, outLen)
            }
        }
        guard status == FLOW_OK else {
            throw FlowError.runtimeError(code: status, message: lastError(rt))
        }
        guard let ptr = outBytes, outLen > 0 else {
            return Data()
        }
        return Data(bytes: ptr, count: outLen)
    }

    /// Verifies and executes a compiled FlowB bytecode image, returning captured stdout.
    public func runBytecode(_ data: Data) throws -> String {
        guard let rt = handle else {
            throw FlowError.initializationFailed
        }
        var outPtr: UnsafeMutablePointer<CChar>? = nil
        let status: Int32 = data.withUnsafeBytes { rawBuffer in
            let base = rawBuffer.bindMemory(to: UInt8.self).baseAddress
            return flow_runtime_run_bytecode(rt, base, data.count, &outPtr)
        }
        defer {
            if let ptr = outPtr {
                flow_runtime_free_string(ptr)
            }
        }
        guard status == FLOW_OK else {
            throw FlowError.runtimeError(code: status, message: lastError(rt))
        }
        guard let ptr = outPtr else {
            return ""
        }
        return String(cString: ptr)
    }

    private func lastError(_ rt: OpaquePointer) -> String {
        guard let ptr = flow_runtime_last_error(rt) else {
            return ""
        }
        return String(cString: ptr)
    }
}
