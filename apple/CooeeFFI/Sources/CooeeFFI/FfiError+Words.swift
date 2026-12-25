// A failed call in the words Rust gives it, so `localizedDescription` can be shown as it is.
import Foundation

extension FfiError: LocalizedError {
    public var errorDescription: String? { description }
}
