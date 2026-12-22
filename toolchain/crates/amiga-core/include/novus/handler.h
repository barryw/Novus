#ifndef NOVUS_HANDLER_H
#define NOVUS_HANDLER_H

struct DosLibrary;
struct DeviceNode;
struct Process;

/* Call once from the handler process after receiving its startup packet and
 * before replying. Pass its live dos.library base (V37+), the packet's device
 * node and the current process. DOS unloads a private image at process exit. */
void novus_handler_take_image(struct DosLibrary *, struct DeviceNode *, struct Process *);

#endif
