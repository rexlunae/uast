import errno
import http
import http.client
import io
import urllib.error
import urllib.response
from http import HTTPMethod, HTTPStatus

print(HTTPStatus.OK, repr(HTTPStatus.OK), HTTPStatus(404).phrase, HTTPStatus.OK.is_success,
      int(HTTPStatus.NOT_FOUND) + 1, HTTPStatus.NOT_FOUND == 404, HTTPStatus['FOUND'].value)
print(HTTPStatus.IM_A_TEAPOT.description, '|', HTTPStatus.NOT_FOUND.is_client_error,
      HTTPStatus.BAD_GATEWAY.is_server_error, HTTPStatus.CONTINUE.is_informational,
      HTTPStatus.SEE_OTHER.is_redirection)
print(len(list(HTTPStatus)), len(HTTPStatus.__members__), sorted(HTTPStatus.__members__)[:4])
print([(s.name, s.value, s.phrase) for s in HTTPStatus][-3:])
print(HTTPMethod.GET, repr(HTTPMethod.GET), HTTPMethod('POST').description, HTTPMethod.GET == 'GET',
      [m.value for m in HTTPMethod])

print(http.client.HTTP_PORT, http.client.HTTPS_PORT, http.client.OK == 200, http.client.NOT_FOUND.phrase,
      http.client.responses[404], len(http.client.responses), sorted(http.client.__all__))
for name in ['HTTPException', 'NotConnected', 'InvalidURL', 'UnknownProtocol', 'UnknownTransferEncoding',
             'UnimplementedFileMode', 'IncompleteRead', 'ImproperConnectionState', 'CannotSendRequest',
             'CannotSendHeader', 'ResponseNotReady', 'BadStatusLine', 'LineTooLong', 'RemoteDisconnected']:
    cls = getattr(http.client, name)
    print(name, [base.__name__ for base in cls.__bases__], issubclass(cls, Exception))
print(http.client.error is http.client.HTTPException)
print(repr(http.client.IncompleteRead(b'abc', 4)), str(http.client.BadStatusLine('')),
      http.client.UnknownProtocol('HTTP/9').version, http.client.LineTooLong('header line'))
try:
    raise http.client.RemoteDisconnected('gone')
except ConnectionResetError as e:
    print(type(e).__name__, e.line, isinstance(e, http.client.BadStatusLine), isinstance(e, OSError))

# What a parser asks of its input: whether it is a response.
stream = io.BytesIO(b'<p>')
print(isinstance(stream, http.client.HTTPResponse), issubclass(http.client.HTTPResponse, io.BufferedIOBase),
      issubclass(http.client.HTTPSConnection, http.client.HTTPConnection))
for host, port in [('example.org', None), ('example.org:8080', None), ('[::1]:81', None), ('h', 9)]:
    connection = http.client.HTTPConnection(host, port)
    print(connection.host, connection.port)
print(http.client.HTTPSConnection('example.org').port)
try:
    http.client.HTTPConnection('example.org:x')
except http.client.InvalidURL as e:
    print('InvalidURL', e)

# The response classes wrap a file.
wrapped = urllib.response.addinfourl(io.BytesIO(b'one\ntwo\n'), {'Content-Type': 'text/plain'},
                                     'http://example.org/', 200)
print(isinstance(wrapped, urllib.response.addbase), wrapped.readline(), wrapped.read(), wrapped.geturl(),
      wrapped.getcode(), wrapped.status, wrapped.info(), wrapped.closed)
with wrapped as same:
    print(same is wrapped)
print(wrapped.closed, wrapped.fp.closed)
try:
    wrapped.__enter__()
except ValueError as e:
    print('ValueError', e)
closed = []
hooked = urllib.response.addclosehook(io.BytesIO(b'x'), closed.append, 'hook ran')
print([line for line in hooked])
hooked.close()
hooked.close()
print(closed, [c.__name__ for c in urllib.response.addinfourl.__mro__[:3]], urllib.response.__all__)

error = urllib.error.URLError('no route')
print(error, error.reason, isinstance(error, OSError), urllib.error.URLError('r', 'f').filename)
failed = urllib.error.HTTPError('http://example.org/x', 404, 'Not Found', {'a': 'b'}, io.BytesIO(b'body'))
print(failed, repr(failed), failed.code, failed.reason, failed.headers, failed.read(), failed.geturl(),
      isinstance(failed, urllib.error.URLError), isinstance(failed, urllib.response.addinfourl))
short = urllib.error.ContentTooShortError('too short', b'part')
print(short, short.content, urllib.error.__all__)


# A response closed is closed as a stream too, and its file with it.
class Socket:
    def __init__(self, data):
        self.file = io.BytesIO(data)

    def makefile(self, mode):
        return self.file


socket = Socket(b'payload')
response = http.client.HTTPResponse(socket)
print(response.closed, response.isclosed(), response.readable())
response.close()
print(response.closed, response.isclosed(), socket.file.closed)
try:
    with response:
        pass
except ValueError as e:
    print('ValueError', e)
response.close()
