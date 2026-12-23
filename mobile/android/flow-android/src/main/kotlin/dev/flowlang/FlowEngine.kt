package dev.flowlang

import java.util.concurrent.atomic.AtomicLong

/** Exception thrown when the embedded Flow compiler or VM reports an error. */
class FlowException(
    val code: Int,
    message: String,
) : RuntimeException(message)

/**
 * Idiomatic Kotlin wrapper around the thread-safe Flow C-ABI runtime.
 *
 * Implements [AutoCloseable] so callers can scope native lifetime with `use { }`.
 */
class FlowEngine : AutoCloseable {
    private val handle = AtomicLong(nativeCreate())

    init {
        if (handle.get() == 0L) {
            throw FlowException(code = 6, message = "Failed to initialize FlowRuntime")
        }
    }

    /** Compiles and executes Flow source code, returning captured stdout. */
    fun eval(source: String): String {
        val ptr = requireHandle()
        return nativeEvalSource(ptr, source)
    }

    /** Compiles Flow source code into a standalone FlowB bytecode image. */
    fun compile(source: String): ByteArray {
        val ptr = requireHandle()
        return nativeCompileBytecode(ptr, source)
    }

    /** Verifies and executes a compiled FlowB bytecode image, returning captured stdout. */
    fun runBytecode(bytecode: ByteArray): String {
        val ptr = requireHandle()
        return nativeRunBytecode(ptr, bytecode)
    }

    /** Returns the last diagnostic recorded on this runtime, or an empty string. */
    fun lastError(): String {
        val ptr = requireHandle()
        return nativeLastError(ptr)
    }

    override fun close() {
        val ptr = handle.getAndSet(0L)
        if (ptr != 0L) {
            nativeDestroy(ptr)
        }
    }

    private fun requireHandle(): Long {
        val ptr = handle.get()
        check(ptr != 0L) { "FlowEngine has already been closed" }
        return ptr
    }

    companion object {
        init {
            System.loadLibrary("flow_jni")
        }

        /** Returns the embedded Flow runtime version string (e.g. "1.0.0"). */
        fun version(): String = nativeVersion()

        @JvmStatic private external fun nativeVersion(): String
        @JvmStatic private external fun nativeCreate(): Long
        @JvmStatic private external fun nativeDestroy(handle: Long)
        @JvmStatic private external fun nativeEvalSource(handle: Long, source: String): String
        @JvmStatic private external fun nativeCompileBytecode(handle: Long, source: String): ByteArray
        @JvmStatic private external fun nativeRunBytecode(handle: Long, bytecode: ByteArray): String
        @JvmStatic private external fun nativeLastError(handle: Long): String
    }
}
