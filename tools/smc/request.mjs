export class RequestError extends Error {
    constructor(status, message) {
        super(message);
        this.status = status;
    }
}

export async function jsonBody(request, limit = 262144) {
    if (request.headers["content-type"]?.split(";")[0].trim().toLowerCase() !== "application/json") {
        throw new RequestError(415, "Expected JSON.");
    }
    let length = 0;
    const chunks = [];
    for await (const chunk of request) {
        length += chunk.length;
        if (length > limit) throw new RequestError(413, "Request too large.");
        chunks.push(chunk);
    }
    try {
        return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(Buffer.concat(chunks)));
    } catch {
        throw new RequestError(400, "Invalid JSON.");
    }
}
